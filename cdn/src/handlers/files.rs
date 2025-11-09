use actix_files::NamedFile;
use actix_multipart::Multipart;
use actix_web::http::header::{
    ContentDisposition, DispositionParam, DispositionType,
};
use actix_web::{error, web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::Error as DieselError;
use diesel::OptionalExtension;
use futures_util::stream::StreamExt;
use mime::Mime;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::fs;
use tracing::{error, info, instrument, warn};
use uuid::Uuid;

use crate::auth::UserAuth;
use crate::job_processor::{Job, JobProcessor};
use crate::models::{
    File, FileLocation, ImageVariantRecord, NewFile, NewFileLocation, StorageNode,
};
use crate::notification::{self, NotificationService};
use crate::schema::{files, image_variants, storage_nodes};
use crate::types::*;
use crate::types::config::*;
use crate::types::internal::FileChanges;

use super::{can_read_file, is_owner, auth_user_id};

async fn find_existing_file_by_checksum(
    pool: &Pool<ConnectionManager<PgConnection>>,
    checksum: &str,
) -> Result<Option<File>, String> {
    let pool = pool.clone();
    let checksum_owned = checksum.to_string();
    web::block(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Error getting DB connection: {e}"))?;
        files::table
            .filter(files::checksum.eq(checksum_owned))
            .select(File::as_select())
            .first::<File>(&mut conn)
            .optional()
            .map_err(|e| format!("Error querying duplicates: {e}"))
    })
    .await
    .map_err(|_| "Blocking error querying duplicates".to_string())?
}

fn sanitize_filename(filename: &str) -> String {
    let candidate = Path::new(filename)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();

    let cleaned: String = candidate
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();

    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '_');
    trimmed.chars().take(255).collect()
}

async fn invalidate_edge_caches(config: &AppConfig, file_path: &str) {
    if config.storage_nodes.is_empty() {
        return;
    }

    let client = reqwest::Client::new();
    let token = config.admin_token.as_deref().unwrap_or("");

    for edge_server in &config.storage_nodes {
        let url = format!("{}/cache-invalidate", edge_server);
        let res = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", token))
            .json(&file_path)
            .send()
            .await;

        if let Err(e) = res {
            warn!("Failed to send invalidation to edge {}: {}", edge_server, e);
        }
    }
}

// Select the best storage node based on available disk space
async fn select_storage_node(
    pool: &Pool<ConnectionManager<PgConnection>>,
    config: &AppConfig,
) -> Option<String> {
    // Try to get healthy storage nodes from database
    let pool_clone = pool.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool_clone.get().ok()?;

        storage_nodes::table
            .filter(storage_nodes::is_healthy.eq(true))
            .order_by(storage_nodes::disk_available_bytes.desc())
            .first::<StorageNode>(&mut conn)
            .optional()
            .ok()
            .flatten()
    })
    .await
    .ok()
    .flatten();

    if let Some(node) = result {
        tracing::info!("Selected storage node {} with {} bytes available",
            node.url, node.disk_available_bytes.unwrap_or(0));
        return Some(node.url);
    }

    // Fallback to random selection from config if no healthy nodes in database
    if !config.storage_nodes.is_empty() {
        let random_node = config.storage_nodes
            .get(rand::random::<usize>() % config.storage_nodes.len())
            .cloned();
        if let Some(ref node) = random_node {
            tracing::warn!("No healthy storage nodes in database, using random fallback: {}", node);
        }
        return random_node;
    }

    None
}

#[instrument(skip(query, payload, pool, config, notification_service, job_processor))]
pub async fn upload_file(
    req: HttpRequest,
    query: web::Query<UploadQuery>,
    mut payload: Multipart,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    notification_service: web::Data<NotificationService>,
    job_processor: web::Data<JobProcessor>,
) -> impl Responder {
    // Support both authenticated and anonymous uploads
    // Anonymous uploads will have owner_id = None and default to private visibility
    let owner_id = auth_user_id(&req);

    if config.storage_nodes.is_empty() {
        error!("No storage nodes configured");
        return HttpResponse::InternalServerError().body("Storage not configured");
    }

    let mut pending_uploads = Vec::new();
    let mut deduplicated_records = Vec::new();
    let mut errors = Vec::new();

    while let Some(Ok(mut field)) = payload.next().await {
        let content_disposition = field.content_disposition().cloned().unwrap();
        let filename = content_disposition.get_filename().map(sanitize_filename).unwrap_or_else(|| Uuid::new_v4().to_string());
        let mime_type = field.content_type().cloned();

        let mut hasher = Sha256::new();
        let mut file_bytes = Vec::new();
        let max_size = config.max_upload_bytes();

        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(data) => {
                    // Check if adding this chunk would exceed the limit
                    if file_bytes.len() + data.len() > max_size {
                        errors.push(format!("File '{}' exceeds maximum size of {} bytes", filename, max_size));
                        break;
                    }
                    hasher.update(&data);
                    file_bytes.extend_from_slice(&data);
                }
                Err(e) => {
                    errors.push(format!("Error reading chunk for file '{}': {}", filename, e));
                    break;
                }
            }
        }

        // Skip this file if it was too large
        if file_bytes.len() > max_size {
            continue;
        }

        let checksum = format!("{:x}", hasher.finalize());

        if let Ok(Some(existing)) = find_existing_file_by_checksum(&pool, &checksum).await {
            deduplicated_records.push(existing);
            continue;
        }

        let storage_node = match select_storage_node(&pool, &config).await {
            Some(node) => node,
            None => {
                errors.push("No storage nodes available".to_string());
                continue;
            }
        };
        let upload_url = format!("{}/chunks/{}", storage_node, checksum);

        let client = reqwest::Client::new();
        let res = client.put(&upload_url).body(file_bytes).send().await;

        match res {
            Ok(response) if response.status().is_success() => {
                let new_file = NewFile {
                    filename,
                    filepath: checksum.clone(), // Filepath is now the checksum
                    checksum: checksum.clone(),
                    thumbnail_filepath: None, // These will be handled by a separate processing service
                    web_optimized_filepath: None,
                    compressed_filepath: None,
                    owner_user_id: owner_id,
                    visibility: if owner_id.is_some() { 1 } else { 0 }, // Unlisted for authenticated, private for anonymous
                };
                pending_uploads.push((new_file, storage_node.clone(), mime_type));
            }
            Ok(response) => {
                let status = response.status();
                let text = response.text().await.unwrap_or_default();
                errors.push(format!("Storage node upload failed with status {}: {}", status, text));
            }
            Err(e) => {
                errors.push(format!("Failed to contact storage node: {}", e));
            }
        }
    }

    let mut inserted_files = Vec::new();
    for (new_file, storage_node_url, mime_type) in pending_uploads {
        let mut conn = match pool.get() {
            Ok(c) => c,
            Err(e) => {
                errors.push(format!("Could not get DB connection: {}", e));
                continue;
            }
        };

        let storage_node_url_clone = storage_node_url.clone();
        let inserted_file: Result<File, _> = web::block(move || {
            conn.transaction(|c| {
                let file = diesel::insert_into(files::table)
                    .values(&new_file)
                    .get_result::<File>(c)?;

                let new_location = NewFileLocation {
                    file_checksum: &file.checksum,
                    storage_node_url: &storage_node_url_clone,
                };

                diesel::insert_into(crate::schema::file_locations::table)
                    .values(&new_location)
                    .execute(c)?;

                Ok(file)
            })
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

        match inserted_file {
            Ok(file) => {
                let checksum = file.checksum.clone();
                let storage_node = storage_node_url.clone();
                let file_clone = file.clone();
                let job_processor_clone = job_processor.clone();
                let notification_service_clone = notification_service.clone();

                tokio::spawn(async move {
                    notification_service_clone.publish(notification::Event::FileUploaded { checksum, storage_node }).await;

                    if let Some(mime) = mime_type {
                        if mime.type_() == "image" {
                            job_processor_clone.submit(Job::ProcessImage { file: file_clone }).await;
                        }
                    }
                });
                inserted_files.push(file);
            }
            Err(e) => {
                errors.push(format!("Failed to insert file metadata: {}", e));
            }
        }
    }

    HttpResponse::Ok().json(json!({
        "inserted": inserted_files,
        "deduplicated": deduplicated_records,
        "errors": errors,
    }))
}

pub async fn list_files(
    req: HttpRequest,
    query: web::Query<FileListQuery>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    let params = query.into_inner();
    let mine = params.mine.unwrap_or(false);

    if mine {
        let Some(user_id) = auth_user_id(&req) else {
            return HttpResponse::Unauthorized().finish();
        };
        let pool_clone = pool.clone();
        let result = web::block(move || {
            let mut conn = pool_clone.get().map_err(|e| e.to_string())?;
            let files = files::table
                .filter(files::owner_user_id.eq(Some(user_id)))
                .order(files::uploaded_at.desc())
                .select(File::as_select())
                .load::<File>(&mut conn)
                .map_err(|e| e.to_string())?;
            Ok::<Vec<File>, String>(files)
        })
        .await;

        match result {
            Ok(Ok(records)) => {
                let summaries: Vec<FileSummary> = records
                    .into_iter()
                    .map(|file| FileSummary {
                        id: file.id,
                        filename: file.filename,
                        uploaded_at: file.uploaded_at,
                        visibility: file.visibility,
                        thumbnail_filepath: file.thumbnail_filepath,
                        web_optimized_filepath: file.web_optimized_filepath,
                        compressed_filepath: file.compressed_filepath,
                    })
                    .collect();
                HttpResponse::Ok().json(summaries)
            }
            Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
            Err(_) => HttpResponse::InternalServerError().body("Blocking error listing files"),
        }
    } else {
        HttpResponse::BadRequest().body("Specify mine=1 to list your files")
    }
}



#[instrument(skip(pool, config, req))]
pub async fn internal_get_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    req: HttpRequest,
) -> impl Responder {
    // Authenticate the request from the edge server
    let admin_token = match config.admin_token() {
        Some(token) => token,
        None => {
            error!("internal_get_file: ADMIN_TOKEN is not set on the origin server.");
            return HttpResponse::InternalServerError().finish();
        }
    };

    let auth_header = req.headers().get("Authorization").and_then(|h| h.to_str().ok());
    if auth_header != Some(&format!("Bearer {}", admin_token)) {
        warn!("internal_get_file: Invalid or missing token from edge server.");
        return HttpResponse::Unauthorized().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("internal_get_file: Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    // Get storage locations for this file
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("internal_get_file: Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    let locations = match locations {
        Ok(locs) if !locs.is_empty() => locs,
        _ => {
            error!("internal_get_file: No storage locations found for file checksum: {}", file_record.checksum);
            return HttpResponse::NotFound().body("File not found on any storage node");
        }
    };

    // Fetch from a random storage node and stream to client
    let location = locations.get(rand::random::<usize>() % locations.len()).unwrap();
    let storage_url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);

    let client = reqwest::Client::new();
    match client.get(&storage_url).send().await {
        Ok(response) if response.status().is_success() => {
            let mut http_response = HttpResponse::Ok();

            // Forward content-type if available
            if let Some(content_type) = response.headers().get("content-type") {
                http_response.insert_header(("content-type", content_type.clone()));
            }

            // Convert reqwest response to actix-web body
            use futures_util::TryStreamExt;
            let stream = response.bytes_stream().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, e)
            });
            http_response.streaming(stream)
        }
        Ok(response) => {
            error!("internal_get_file: Storage node returned status {}", response.status());
            HttpResponse::BadGateway().body("Failed to fetch from storage node")
        }
        Err(e) => {
            error!("internal_get_file: Failed to contact storage node: {}", e);
            HttpResponse::BadGateway().body("Failed to contact storage node")
        }
    }
}


#[instrument(skip(pool, auth))]
pub async fn download_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    auth: Option<UserAuth>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    let user_id = auth.map(|u| u.0);
    if !can_read_file(&file_record, user_id) {
        return HttpResponse::Forbidden().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    match locations {
        Ok(locs) if !locs.is_empty() => {
            let location = locs.get(rand::random::<usize>() % locs.len()).unwrap();
            let redirect_url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);
            HttpResponse::Found()
                .append_header(("Location", redirect_url))
                .finish()
        }
        _ => {
            error!("No storage locations found for file checksum: {}", file_record.checksum);
            HttpResponse::NotFound().body("File not found on any storage node")
        }
    }
}


pub async fn update_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    auth: UserAuth,
    payload: web::Json<UpdateFileRequest>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    if !is_owner(&file_record, Some(auth.0)) {
        return HttpResponse::Forbidden().finish();
    }

    let filename_to_update = payload.filename.clone();
    let visibility_to_update = payload.visibility;

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let config_clone = config.clone();
    let file_record_clone = file_record.clone();
    let visibility_changed = visibility_to_update.is_some();
    match web::block(move || {
        let mut changes = FileChanges::default();
        if let Some(ref filename) = filename_to_update {
            changes.filename = Some(filename.as_str());
        }
        if let Some(visibility) = visibility_to_update {
            changes.visibility = Some(visibility);
        }

        diesel::update(files::table.find(file_id))
            .set(&changes)
            .execute(&mut conn)
    })
    .await
    {
        Ok(_) => {
            // If visibility changed, invalidate edge caches
            if visibility_changed {
                tokio::spawn(async move {
                    invalidate_edge_caches(&config_clone, &file_record_clone.filepath).await;
                    if let Some(thumb) = &file_record_clone.thumbnail_filepath {
                        invalidate_edge_caches(&config_clone, thumb).await;
                    }
                    if let Some(web) = &file_record_clone.web_optimized_filepath {
                        invalidate_edge_caches(&config_clone, web).await;
                    }
                    if let Some(comp) = &file_record_clone.compressed_filepath {
                        invalidate_edge_caches(&config_clone, comp).await;
                    }
                });
            }
            HttpResponse::Ok().finish()
        }
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn list_variants(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    let id = *file_id;
    let pool_clone = pool.clone();

    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        let file_exists = files::table
            .filter(files::id.eq(id))
            .select(files::id)
            .first::<i32>(&mut conn)
            .optional()
            .map_err(|e| e.to_string())?;

        if file_exists.is_none() {
            return Ok::<(bool, Vec<ImageVariantRecord>), String>((false, Vec::new()));
        }

        let variants = image_variants::table
            .filter(image_variants::file_id.eq(id))
            .order(image_variants::created_at.asc())
            .select(ImageVariantRecord::as_select())
            .load::<ImageVariantRecord>(&mut conn)
            .map_err(|e| e.to_string())?;

        Ok((true, variants))
    })
    .await;

    match result {
        Ok(Ok((exists, variants))) => {
            if !exists {
                HttpResponse::NotFound().finish()
            } else {
                let summaries: Vec<VariantSummary> = variants
                    .into_iter()
                    .map(|variant| VariantSummary {
                        file_id: variant.file_id,
                        kind: variant.kind,
                        label: variant.label,
                        filepath: variant.filepath,
                        width: variant.width as u32,
                        height: variant.height as u32,
                        mime: variant.mime,
                    })
                    .collect();
                HttpResponse::Ok().json(summaries)
            }
        }
        Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error retrieving variants"),
    }
}

pub async fn resolve_best_variant(
    req: HttpRequest,
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    query: web::Query<ResolveQuery>,
) -> impl Responder {
    let id = *file_id;
    let accept = req
        .headers()
        .get(actix_web::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let prefer_format = query
        .format
        .as_ref()
        .map(|s| s.as_str())
        .unwrap_or("");
    let prefer_size = query
        .size
        .as_ref()
        .map(|s| s.as_str())
        .unwrap_or("web");

    let pool2 = pool.clone();
    let result = web::block(move || {
        let mut conn = pool2.get().map_err(|e| e.to_string())?;
        let variants = image_variants::table
            .filter(image_variants::file_id.eq(id))
            .select(ImageVariantRecord::as_select())
            .load::<ImageVariantRecord>(&mut conn)
            .map_err(|e| e.to_string())?;
        Ok::<Vec<ImageVariantRecord>, String>(variants)
    })
    .await;

    let Ok(Ok(variants)) = result else {
        return HttpResponse::InternalServerError().body("Error loading variants");
    };

    // Load file for visibility
    let pool3 = pool.clone();
    let file_fetch = web::block(move || {
        let mut conn = pool3.get().map_err(|e| e.to_string())?;
        files::table.find(id).select(File::as_select()).first::<File>(&mut conn).map_err(|e| e.to_string())
    }).await;
    let Ok(Ok(file)) = file_fetch else { return HttpResponse::NotFound().finish() };
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);
    if !can_read_file(&file, user_id) { return HttpResponse::Forbidden().finish(); }

    let mut candidates = variants;
    // size filtering
    candidates.retain(|v| match prefer_size {
        "thumbnail" => v.kind == "thumbnail",
        "web" => v.kind == "web",
        "full" => v.kind == "full",
        _ => true,
    });

    // format preference or Accept negotiation
    let pick = |mime: &str| candidates.iter().find(|v| v.mime == mime);
    let chosen = if matches!(prefer_format, "avif" | "webp" | "jpeg" | "png") {
        match prefer_format {
            "avif" => pick("image/avif"),
            "webp" => pick("image/webp"),
            "jpeg" => pick("image/jpeg"),
            "png" => pick("image/png"),
            _ => None,
        }
    } else {
        if accept.contains("image/avif") {
            pick("image/avif")
        } else if accept.contains("image/webp") {
            pick("image/webp")
        } else if accept.contains("image/jpeg") {
            pick("image/jpeg")
        } else if accept.contains("image/png") {
            pick("image/png")
        } else {
            candidates.first()
        }
    };

    if let Some(v) = chosen {
        return HttpResponse::Ok().json(VariantSummary {
            file_id: v.file_id,
            kind: v.kind.clone(),
            label: v.label.clone(),
            filepath: v.filepath.clone(),
            width: v.width as u32,
            height: v.height as u32,
            mime: v.mime.clone(),
        });
    }

    HttpResponse::NotFound().body("No matching variant")
}

#[instrument(skip(pool, config, auth, notification_service))]
pub async fn delete_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    auth: UserAuth,
    notification_service: web::Data<NotificationService>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    if !is_owner(&file_record, Some(auth.0)) {
        return HttpResponse::Forbidden().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Vec<FileLocation> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .unwrap_or_else(|_| Ok(Vec::new()))
    .unwrap_or_default();

    let client = reqwest::Client::new();
    for location in locations {
        let url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);
        if let Err(e) = client.delete(&url).send().await {
            warn!("Failed to delete chunk from storage node {}: {}", location.storage_node_url, e);
        }
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let _ = web::block(move || {
        conn.transaction(|c| {
            diesel::delete(crate::schema::file_locations::table
                .filter(crate::schema::file_locations::file_checksum.eq(&checksum)))
                .execute(c)?;

            diesel::delete(files::table.find(file_id)).execute(c)
        })
    }).await;

    let checksum = file_record.checksum.clone();
    tokio::spawn(async move {
        notification_service.publish(notification::Event::FileDeleted { checksum }).await;
    });

    HttpResponse::Ok().finish()
}
