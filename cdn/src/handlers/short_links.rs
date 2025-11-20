use actix_files::NamedFile;
use actix_web::http::header::{
    ContentDisposition, DispositionParam, DispositionType,
};
use actix_web::{error, web, HttpRequest, HttpResponse, Responder};
use chrono::{Duration as ChronoDuration, Utc};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::OptionalExtension;
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::error;
use uuid::Uuid;

use crate::models::{File, FileLocation, ImageVariantRecord, NewShortLink, ShortLink};
use crate::schema::{files, image_variants, short_links};
use crate::types::{CreateShortLinkRequest, ShortLinkResponse};
use crate::types::config::AppConfig;

use super::{can_read_file, auth_user_id, is_owner};

pub async fn create_short_link(
    req: HttpRequest,
    file_id: web::Path<i32>,
    payload: web::Json<CreateShortLinkRequest>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    // Owner-only (replaces admin-only behavior)
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);

    let request = payload.into_inner();
    let id = *file_id;
    let pool_clone = pool.clone();

    let expires_at = request
        .expires_in_seconds
        .map(|seconds| Utc::now() + ChronoDuration::seconds(seconds as i64));

    let result = web::block(
        move || -> Result<(ShortLink, Option<ImageVariantRecord>), String> {
            use diesel::prelude::*;

            let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

            let file = files::table
                .filter(files::id.eq(id))
                .select(File::as_select())
                .first::<File>(&mut conn)
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "NOT_FOUND".to_string())?;

            if !is_owner(&file, user_id) { return Err("FORBIDDEN".into()); }

            let target_variant = if let Some(variant_id) = request.variant_id {
                let variant = image_variants::table
                    .filter(image_variants::id.eq(variant_id))
                    .filter(image_variants::file_id.eq(id))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?;
                variant
            } else if let Some(label) = request.variant_label.as_ref() {
                let variant = image_variants::table
                    .filter(image_variants::file_id.eq(id))
                    .filter(image_variants::label.eq(label))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?;
                variant
            } else {
                None
            };

            if (request.variant_id.is_some() || request.variant_label.is_some())
                && target_variant.is_none()
            {
                return Err("VARIANT_NOT_FOUND".into());
            }

            let mut slug = generate_slug();
            let mut attempts = 0;
            let inserted_link;
            let target_variant_id = target_variant.as_ref().map(|variant| variant.id);

            loop {
                let new_link = NewShortLink {
                    slug: slug.clone(),
                    file_id: Some(file.id),
                    variant_id: target_variant_id,
                    expires_at,
                };

                match diesel::insert_into(short_links::table)
                    .values(&new_link)
                    .returning(ShortLink::as_select())
                    .get_result::<ShortLink>(&mut conn)
                {
                    Ok(link) => {
                        inserted_link = link;
                        break;
                    }
                    Err(diesel::result::Error::DatabaseError(
                        diesel::result::DatabaseErrorKind::UniqueViolation,
                        _,
                    )) => {
                        attempts += 1;
                        if attempts > 5 {
                            return Err("CONFLICT".into());
                        }
                        slug = generate_slug();
                    }
                    Err(e) => return Err(e.to_string()),
                };
            }

            Ok((inserted_link, target_variant))
        },
    )
    .await;

    match result {
        Ok(Ok((short_link, variant))) => {
            let base = config
                .public_base_url()
                .map(|base| base.trim_end_matches('/').to_string());
            let url = match base {
                Some(base) if !base.is_empty() => format!("{}/s/{}", base, short_link.slug),
                _ => format!("/s/{}", short_link.slug),
            };

            let response = ShortLinkResponse {
                slug: short_link.slug.clone(),
                url,
                target_kind: if variant.is_some() { "variant" } else { "file" }.to_string(),
                target_label: variant.as_ref().map(|v| v.label.clone()),
                expires_at: short_link.expires_at,
            };

            HttpResponse::Ok().json(response)
        }
        Ok(Err(message)) if message == "NOT_FOUND" => HttpResponse::NotFound().finish(),
        Ok(Err(message)) if message == "FORBIDDEN" => HttpResponse::Forbidden().finish(),
        Ok(Err(message)) if message == "VARIANT_NOT_FOUND" => {
            HttpResponse::BadRequest().body("Variant not found for this file")
        }
        Ok(Err(message)) if message == "CONFLICT" => {
            HttpResponse::Conflict().body("Unable to generate a unique slug")
        }
        Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error creating short link"),
    }
}

pub async fn resolve_short_link(
    req: HttpRequest,
    slug: web::Path<String>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> Result<HttpResponse, actix_web::Error> {
    let slug_value = slug.into_inner();

    // Parse slug and optional size parameter
    // Supports formats:
    //   - "abc123_480"       -> base: "abc123", size: "web-480"
    //   - "abc123_stub_480"  -> base: "abc123", size: "web-480"
    //   - "abc123_640"       -> base: "abc123", size: "web-640"
    //   - "abc123_stub_640"  -> base: "abc123", size: "web-640"
    let (base_slug, size_label) = if slug_value.contains("_stub_") {
        // Handle "abc123_stub_480" format
        if let Some(stub_pos) = slug_value.find("_stub_") {
            let potential_slug = &slug_value[..stub_pos];
            let potential_size = &slug_value[stub_pos + 6..]; // Skip "_stub_"

            // Validate size parameter
            if potential_size == "480" || potential_size == "640" || potential_size == "800" ||
               potential_size == "1280" || potential_size == "1920" {
                (potential_slug.to_string(), Some(format!("web-{}", potential_size)))
            } else {
                (slug_value.clone(), None)
            }
        } else {
            (slug_value.clone(), None)
        }
    } else if let Some(underscore_pos) = slug_value.rfind('_') {
        // Handle "abc123_480" format
        let potential_slug = &slug_value[..underscore_pos];
        let potential_size = &slug_value[underscore_pos + 1..];

        // Validate size parameter
        if potential_size == "480" || potential_size == "640" || potential_size == "800" ||
           potential_size == "1280" || potential_size == "1920" {
            (potential_slug.to_string(), Some(format!("web-{}", potential_size)))
        } else {
            (slug_value.clone(), None)
        }
    } else {
        (slug_value.clone(), None)
    };

    let pool_clone = pool.clone();

    let result = web::block(
        move || -> Result<(ShortLink, Option<ImageVariantRecord>, Option<File>), String> {
            let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

            let link = short_links::table
                .filter(short_links::slug.eq(&base_slug))
                .select(ShortLink::as_select())
                .first::<ShortLink>(&mut conn)
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "NOT_FOUND".to_string())?;

            if let Some(expires_at) = link.expires_at {
                if expires_at < Utc::now() {
                    let _ = diesel::delete(short_links::table.filter(short_links::id.eq(link.id)))
                        .execute(&mut conn);
                    return Err("GONE".into());
                }
            }

            // Get the file_id for the link
            let file_id = link.file_id.ok_or_else(|| "NOT_FOUND".to_string())?;

            // If a size label is specified, try to find that variant
            let variant = if let Some(ref label) = size_label {
                // Look for the specific size variant
                image_variants::table
                    .filter(image_variants::file_id.eq(file_id))
                    .filter(image_variants::label.eq(label))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?
            } else if let Some(variant_id) = link.variant_id {
                // Use the variant specified in the short link
                image_variants::table
                    .filter(image_variants::id.eq(variant_id))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?
            } else {
                None
            };

            let file = if variant.is_none() {
                files::table
                    .filter(files::id.eq(file_id))
                    .select(File::as_select())
                    .first::<File>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?
            } else {
                None
            };

            Ok((link, variant, file))
        },
    )
    .await;

    let (_short_link, variant, file) = match result {
        Ok(Ok(data)) => data,
        Ok(Err(message)) if message == "NOT_FOUND" => return Ok(HttpResponse::NotFound().finish()),
        Ok(Err(message)) if message == "GONE" => return Ok(HttpResponse::Gone().finish()),
        Ok(Err(message)) => return Ok(HttpResponse::InternalServerError().body(message)),
        Err(_) => {
            return Ok(
                HttpResponse::InternalServerError().body("Blocking error resolving short link")
            )
        }
    };

    // Visibility enforcement
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);

    if let Some(file) = &file {
        if !can_read_file(file, user_id) { return Err(error::ErrorForbidden("Forbidden")); }
    }

    if let Some(variant) = variant {
        let path = PathBuf::from(&variant.filepath);
        let mut named_file = NamedFile::open_async(path)
            .await
            .map_err(|_| error::ErrorNotFound("Variant file not found"))?;

        if let Ok(mime) = variant.mime.parse::<mime::Mime>() {
            named_file = named_file.set_content_type(mime);
        }

        let disposition = ContentDisposition {
            disposition: DispositionType::Inline,
            parameters: vec![DispositionParam::Filename(variant.label.clone())],
        };

        let response = named_file
            .set_content_disposition(disposition)
            .use_last_modified(true)
            .use_etag(true)
            .respond_to(&req)
            .map_into_boxed_body();

        return Ok(response);
    }

    let file = file.ok_or_else(|| error::ErrorNotFound("File not found"))?;

    // Query file locations from storage nodes
    let checksum = file.checksum.clone();
    let pool_clone = pool.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res);

    match locations {
        Ok(locs) if !locs.is_empty() => {
            // We already checked !is_empty(), so array access is safe
            let location = &locs[rand::random::<usize>() % locs.len()];
            let storage_url = format!("{}/chunks/{}", location.storage_node_url, file.checksum);

            // Proxy the file from storage node with proper MIME type and inline disposition
            let client = crate::http_client::get_client();
            let request = crate::handlers::files::helpers::create_signed_request(
                client,
                reqwest::Method::GET,
                &storage_url,
                Vec::new(),
            );
            let response = request
                .send()
                .await
                .map_err(|e| error::ErrorInternalServerError(format!("Failed to fetch from storage node: {}", e)))?;

            if !response.status().is_success() {
                return Ok(HttpResponse::NotFound().body("File not found on storage node"));
            }

            // Determine MIME type from filename
            let mime_type = mime_guess::from_path(&file.filename)
                .first_or_octet_stream()
                .to_string();

            // Stream the response with proper headers
            let mut http_response = HttpResponse::Ok();
            http_response.content_type(mime_type);
            http_response.insert_header(("Content-Disposition", format!("inline; filename=\"{}\"", file.filename)));

            let bytes = response.bytes()
                .await
                .map_err(|e| error::ErrorInternalServerError(format!("Failed to read response: {}", e)))?;

            Ok(http_response.body(bytes))
        }
        _ => {
            error!("No storage locations found for file checksum: {}", file.checksum);
            Ok(HttpResponse::NotFound().body("File not found on any storage node"))
        }
    }
}

pub async fn list_short_links(
    req: HttpRequest,
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    let Some(user_id) = auth_user_id(&req) else {
        return HttpResponse::Unauthorized().finish();
    };

    let id = *file_id;
    let pool_clone = pool.clone();
    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        let file = files::table
            .filter(files::id.eq(id))
            .select(File::as_select())
            .first::<File>(&mut conn)
            .optional()
            .map_err(|e| e.to_string())?;

        let Some(file) = file else { return Ok::<Option<(File, Vec<(ShortLink, Option<ImageVariantRecord>)>)>, String>(None); };

        let links = short_links::table
            .filter(short_links::file_id.eq(id))
            .order(short_links::created_at.desc())
            .select(ShortLink::as_select())
            .load::<ShortLink>(&mut conn)
            .map_err(|e| e.to_string())?;

        let variant_ids: Vec<i32> = links.iter().filter_map(|l| l.variant_id).collect();
        let mut variant_map: HashMap<i32, ImageVariantRecord> = HashMap::new();
        if !variant_ids.is_empty() {
            let variants = image_variants::table
                .filter(image_variants::id.eq_any(&variant_ids))
                .select(ImageVariantRecord::as_select())
                .load::<ImageVariantRecord>(&mut conn)
                .map_err(|e| e.to_string())?;
            for variant in variants {
                variant_map.insert(variant.id, variant);
            }
        }

        let combined = links
            .into_iter()
            .map(|link| {
                let variant = link.variant_id.and_then(|id| variant_map.remove(&id));
                (link, variant)
            })
            .collect();

        Ok(Some((file, combined)))
    })
    .await;

    let (file, links) = match result {
        Ok(Ok(Some(data))) => data,
        Ok(Ok(None)) => return HttpResponse::NotFound().finish(),
        Ok(Err(message)) => return HttpResponse::InternalServerError().body(message),
        Err(_) => return HttpResponse::InternalServerError().body("Blocking error loading short links"),
    };

    if !is_owner(&file, Some(user_id)) {
        return HttpResponse::Forbidden().finish();
    }

    let base = config
        .public_base_url()
        .map(|base| base.trim_end_matches('/').to_string());

    let responses: Vec<ShortLinkResponse> = links
        .into_iter()
        .map(|(link, variant)| {
            let url = match base.as_ref() {
                Some(base) if !base.is_empty() => format!("{}/s/{}", base, link.slug),
                _ => format!("/s/{}", link.slug),
            };
            ShortLinkResponse {
                slug: link.slug,
                url,
                target_kind: if variant.is_some() { "variant".to_string() } else { "file".to_string() },
                target_label: variant.as_ref().map(|v| v.label.clone()),
                expires_at: link.expires_at,
            }
        })
        .collect();

    HttpResponse::Ok().json(responses)
}

fn generate_slug() -> String {
    let mut slug = Uuid::new_v4().to_string().replace('-', "");
    slug.truncate(12);
    slug
}

/// API endpoint for edge servers to resolve a short URL slug to file metadata
/// This allows edge servers to handle short URLs without serving files directly
///
/// Expected to be called by edge servers with ADMIN_TOKEN authentication
#[derive(serde::Serialize)]
pub struct ShortLinkResolutionResponse {
    pub file_id: i32,
    pub checksum: String,
    pub filename: String,
    pub content_type: String,
    pub visibility: i32,
}

pub async fn resolve_short_link_for_edge(
    slug: web::Path<String>,
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    // Authenticate edge server request using admin token
    let admin_token = match config.admin_token() {
        Some(token) => token,
        None => {
            error!("resolve_short_link_for_edge: ADMIN_TOKEN is not set");
            return HttpResponse::InternalServerError().finish();
        }
    };

    let auth_header = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    if auth_header != Some(&format!("Bearer {}", admin_token)) {
        return HttpResponse::Unauthorized().body("Invalid or missing authentication");
    }

    let slug_str = slug.into_inner();

    // Resolve slug to file
    let pool_clone = pool.clone();
    let result = web::block(move || -> Result<(ShortLink, File), String> {
        use diesel::prelude::*;

        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        // Find short link
        let link = short_links::table
            .filter(short_links::slug.eq(&slug_str))
            .select(ShortLink::as_select())
            .first::<ShortLink>(&mut conn)
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "NOT_FOUND".to_string())?;

        // Check if expired
        if let Some(exp) = link.expires_at {
            if exp < Utc::now() {
                return Err("EXPIRED".to_string());
            }
        }

        // Get file ID (prioritize variant's file over direct file link)
        let file_id = if let Some(variant_id) = link.variant_id {
            let variant = image_variants::table
                .filter(image_variants::id.eq(variant_id))
                .select(ImageVariantRecord::as_select())
                .first::<ImageVariantRecord>(&mut conn)
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "VARIANT_NOT_FOUND".to_string())?;
            variant.file_id
        } else {
            link.file_id.ok_or_else(|| "INVALID_LINK".to_string())?
        };

        // Get file metadata
        let file = files::table
            .filter(files::id.eq(file_id))
            .select(File::as_select())
            .first::<File>(&mut conn)
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "FILE_NOT_FOUND".to_string())?;

        Ok((link, file))
    })
    .await;

    match result {
        Ok(Ok((_, file))) => {
            let response = ShortLinkResolutionResponse {
                file_id: file.id,
                checksum: file.checksum,
                filename: file.filename,
                content_type: file.content_type.unwrap_or_else(|| "application/octet-stream".to_string()),
                visibility: file.visibility as i32,
            };
            HttpResponse::Ok().json(response)
        }
        Ok(Err(e)) => {
            if e == "NOT_FOUND" || e == "FILE_NOT_FOUND" || e == "VARIANT_NOT_FOUND" {
                HttpResponse::NotFound().body("Short URL not found")
            } else if e == "EXPIRED" {
                HttpResponse::Gone().body("Short URL has expired")
            } else {
                error!("Error resolving short URL for edge: {}", e);
                HttpResponse::InternalServerError().body("Failed to resolve short URL")
            }
        }
        Err(_) => HttpResponse::InternalServerError().body("Database error"),
    }
}
