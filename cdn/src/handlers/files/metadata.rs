use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::Error as DieselError;
use diesel::OptionalExtension;
use tracing::{error, instrument};

use crate::auth::UserAuth;
use crate::cache::FileCache;
use crate::models::{File, ImageVariantRecord};
use crate::schema::{files, image_variants};
use crate::types::*;
use crate::types::config::AppConfig;
use crate::types::internal::FileChanges;

use super::{can_read_file, is_owner, auth_user_id};
use super::helpers::invalidate_edge_caches;

pub async fn list_files(
    req: HttpRequest,
    query: web::Query<FileListQuery>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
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
                    .map(|file| {
                        let cdn_url = format!("{}/media/{}",
                            config.public_base_url().unwrap_or(""),
                            file.filepath
                        );
                        let thumbnail_url = file.thumbnail_filepath.as_ref().map(|thumb| {
                            format!("{}/media/{}",
                                config.public_base_url().unwrap_or(""),
                                thumb
                            )
                        });

                        FileSummary {
                            id: file.id,
                            filename: file.filename,
                            content_type: file.content_type.unwrap_or_else(|| "application/octet-stream".to_string()),
                            size: file.file_size.unwrap_or(0),
                            upload_date: file.uploaded_at,
                            cdn_url,
                            thumbnail_url,
                            visibility: file.visibility,
                            thumbnail_filepath: file.thumbnail_filepath,
                            web_optimized_filepath: file.web_optimized_filepath,
                            compressed_filepath: file.compressed_filepath,
                        }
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

pub async fn update_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    cache: web::Data<FileCache>,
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
            // Invalidate origin cache for this file
            cache.invalidate_file(file_id).await;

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

    // Size filtering - match by kind or label
    candidates.retain(|v| match prefer_size {
        "thumbnail" => v.kind == "thumbnail",
        "small" => v.label.contains("small") || v.label.contains("thumbnail"),
        "medium" => v.label.contains("medium") || v.kind == "web_optimized",
        "large" => v.label.contains("large"),
        "original" | "full" => v.label.contains("original"),
        _ => true, // no size filter
    });

    // Format preference with improved negotiation
    // Helper to find best variant by format and optionally size
    let pick_best = |mime: &str| -> Option<&ImageVariantRecord> {
        // First, try to find exact size match
        let size_match = candidates.iter().find(|v| v.mime == mime && v.label.contains(prefer_size));
        if size_match.is_some() {
            return size_match;
        }
        // Fall back to any variant of this format
        candidates.iter().find(|v| v.mime == mime)
    };

    let chosen = if !prefer_format.is_empty() {
        // Explicit format requested
        match prefer_format {
            "avif" => pick_best("image/avif"),
            "webp" => pick_best("image/webp"),
            "jpeg" | "jpg" => pick_best("image/jpeg"),
            "png" => pick_best("image/png"),
            _ => None,
        }
    } else {
        // Content negotiation based on Accept header (prefer modern formats)
        if accept.contains("image/avif") {
            pick_best("image/avif")
        } else if accept.contains("image/webp") {
            pick_best("image/webp")
        } else if accept.contains("image/jpeg") {
            pick_best("image/jpeg")
        } else if accept.contains("image/png") {
            pick_best("image/png")
        } else {
            // Fallback: prefer modern formats even if not in Accept header
            pick_best("image/avif")
                .or_else(|| pick_best("image/webp"))
                .or_else(|| pick_best("image/jpeg"))
                .or_else(|| pick_best("image/png"))
                .or_else(|| candidates.first())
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
