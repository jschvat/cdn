use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::Error as DieselError;
use tracing::{error, instrument, warn};
use std::path::PathBuf;

use crate::auth::UserAuth;
use crate::cache::{CachedFileMetadata, FileCache};
use crate::models::{File, FileLocation};
use crate::schema::files;
use crate::types::config::AppConfig;


#[instrument(skip(pool, config, req, cache))]
pub async fn internal_get_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    cache: web::Data<FileCache>,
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

    let file_id = file_id.into_inner();

    // Try cache first
    let file_record = if let Some(cached) = cache.get_file_metadata(file_id).await {
        cached
    } else {
        // Cache miss - query database
        let mut conn = match pool.get() {
            Ok(c) => c,
            Err(e) => {
                error!("internal_get_file: Could not get DB connection: {}", e);
                return HttpResponse::InternalServerError().finish();
            }
        };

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

        // Populate cache
        let cached_metadata = CachedFileMetadata {
            id: file_record.id,
            filename: file_record.filename.clone(),
            filepath: PathBuf::from(&file_record.filepath),
            checksum: file_record.checksum.clone(),
            owner_user_id: file_record.owner_user_id,
            visibility: file_record.visibility,
            file_size: None, // File size not stored in database
        };
        cache.set_file_metadata(cached_metadata.clone()).await;

        std::sync::Arc::new(cached_metadata)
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

    // Try fetching from storage nodes with failover
    let client = crate::http_client::get_client();
    let checksum = file_record.checksum.clone();

    // Shuffle locations to randomize which node we try first, then iterate through all
    let mut shuffled_locations = locations.clone();
    use rand::seq::SliceRandom;
    shuffled_locations.shuffle(&mut rand::thread_rng());

    let mut last_error = None;

    for (attempt, location) in shuffled_locations.iter().enumerate() {
        let storage_url = format!("{}/chunks/{}", location.storage_node_url, checksum);

        tracing::debug!(
            "Attempt {} of {}: Trying storage node {}",
            attempt + 1,
            shuffled_locations.len(),
            location.storage_node_url
        );

        let request = super::helpers::create_signed_request(
            client,
            reqwest::Method::GET,
            &storage_url,
            Vec::new(), // GET has empty body
        );

        match request.send().await {
            Ok(response) if response.status().is_success() => {
                tracing::info!(
                    "Successfully fetched file from storage node {} on attempt {}",
                    location.storage_node_url,
                    attempt + 1
                );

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
                return http_response.streaming(stream);
            }
            Ok(response) => {
                let status = response.status();
                tracing::warn!(
                    "Storage node {} returned error status {} on attempt {}",
                    location.storage_node_url,
                    status,
                    attempt + 1
                );
                last_error = Some(format!("Storage node returned {}", status));
                // Try next node
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to contact storage node {} on attempt {}: {}",
                    location.storage_node_url,
                    attempt + 1,
                    e
                );
                last_error = Some(format!("Connection failed: {}", e));
                // Try next node
            }
        }
    }

    // All nodes failed
    error!(
        "internal_get_file: All {} storage nodes failed for checksum {}. Last error: {:?}",
        shuffled_locations.len(),
        checksum,
        last_error
    );
    HttpResponse::BadGateway().body(format!(
        "File unavailable: all {} storage nodes failed",
        shuffled_locations.len()
    ))
}


#[instrument(skip(pool, auth, cache))]
pub async fn download_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    cache: web::Data<FileCache>,
    auth: Option<UserAuth>,
) -> impl Responder {
    let file_id = file_id.into_inner();

    // Try cache first
    let (checksum, owner_user_id, visibility) = if let Some(cached) = cache.get_file_metadata(file_id).await {
        (cached.checksum.clone(), cached.owner_user_id, cached.visibility)
    } else {
        // Cache miss - query database
        let mut conn = match pool.get() {
            Ok(c) => c,
            Err(e) => {
                error!("Could not get DB connection: {}", e);
                return HttpResponse::InternalServerError().finish();
            }
        };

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

        let checksum = file_record.checksum.clone();
        let owner = file_record.owner_user_id;
        let vis = file_record.visibility;

        // Populate cache
        let cached_metadata = CachedFileMetadata {
            id: file_record.id,
            filename: file_record.filename.clone(),
            filepath: PathBuf::from(&file_record.filepath),
            checksum: file_record.checksum.clone(),
            owner_user_id: file_record.owner_user_id,
            visibility: file_record.visibility,
            file_size: None, // File size not stored in database
        };
        cache.set_file_metadata(cached_metadata).await;

        (checksum, owner, vis)
    };

    // Check permissions
    let user_id = auth.map(|u| u.0);
    let can_read = match visibility {
        2 => true, // Public
        1 => true, // Unlisted
        _ => owner_user_id == user_id, // Private - owner only
    };

    if !can_read {
        return HttpResponse::Forbidden().finish();
    }

    // Get storage locations
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum_clone = checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum_clone))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    match locations {
        Ok(locs) if !locs.is_empty() => {
            // Query health status of storage nodes
            let mut conn = match pool.get() {
                Ok(c) => c,
                Err(e) => {
                    error!("Could not get DB connection for health check: {}", e);
                    // Fallback to random selection
                    // We already checked !locs.is_empty() above, but be defensive
                    if locs.is_empty() {
                        error!("Unexpected: locations list became empty");
                        return HttpResponse::NotFound().body("No storage nodes available");
                    }
                    let location = &locs[rand::random::<usize>() % locs.len()];
                    let redirect_url = format!("{}/chunks/{}", location.storage_node_url, checksum);
                    return HttpResponse::Found()
                        .append_header(("Location", redirect_url))
                        .finish();
                }
            };

            // Get storage node health status
            let storage_urls: Vec<String> = locs.iter().map(|l| l.storage_node_url.clone()).collect();
            let healthy_nodes: Vec<String> = web::block(move || {
                use crate::schema::storage_nodes;
                storage_nodes::table
                    .filter(storage_nodes::url.eq_any(&storage_urls))
                    .filter(storage_nodes::is_healthy.eq(true))
                    .select(storage_nodes::url)
                    .load::<String>(&mut conn)
            })
            .await
            .unwrap_or_else(|_| Ok(Vec::new()))
            .unwrap_or_default();

            // Filter to healthy locations, or use all if none are healthy
            let available_locs: Vec<&FileLocation> = if !healthy_nodes.is_empty() {
                locs.iter()
                    .filter(|loc| healthy_nodes.contains(&loc.storage_node_url))
                    .collect()
            } else {
                tracing::warn!("No healthy storage nodes found, using all available nodes");
                locs.iter().collect()
            };

            if available_locs.is_empty() {
                error!("No available storage locations for file checksum: {}", checksum);
                return HttpResponse::NotFound().body("File not found on any storage node");
            }

            // Randomly select from available (preferably healthy) nodes
            let location = available_locs[rand::random::<usize>() % available_locs.len()];
            let redirect_url = format!("{}/chunks/{}", location.storage_node_url, checksum);

            tracing::info!(
                "Redirecting to storage node {} ({} healthy of {} total)",
                location.storage_node_url,
                healthy_nodes.len(),
                locs.len()
            );

            HttpResponse::Found()
                .append_header(("Location", redirect_url))
                .finish()
        }
        _ => {
            error!("No storage locations found for file checksum: {}", checksum);
            HttpResponse::NotFound().body("File not found on any storage node")
        }
    }
}

/// Public media handler that serves files from local uploads or fetches from distributed storage
#[instrument(skip(pool, config, cache, req))]
pub async fn serve_media(
    filepath: web::Path<String>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    cache: web::Data<FileCache>,
    req: HttpRequest,
) -> impl Responder {
    let filepath = filepath.into_inner();

    // First, try to serve from local uploads directory (legacy files)
    let local_path = config.uploads_root().join(&filepath);
    if local_path.exists() && local_path.is_file() {
        tracing::debug!("Serving file from local uploads: {}", filepath);
        return match actix_files::NamedFile::open(&local_path) {
            Ok(file) => file.into_response(&req),
            Err(e) => {
                error!("Failed to open local file {}: {}", filepath, e);
                HttpResponse::InternalServerError().finish()
            }
        };
    }

    // Not in local uploads - this might be a distributed storage file
    // For distributed storage, the filepath IS the checksum
    tracing::debug!("File not in local uploads, checking distributed storage for checksum: {}", filepath);

    // Query database to find storage locations for this checksum
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = filepath.clone();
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
            tracing::warn!("File not found in local uploads or distributed storage: {}", filepath);
            return HttpResponse::NotFound().finish();
        }
    };

    // Fetch from storage nodes with failover
    let client = crate::http_client::get_client();

    use rand::seq::SliceRandom;
    let mut shuffled_locations = locations.clone();
    shuffled_locations.shuffle(&mut rand::thread_rng());

    for (attempt, location) in shuffled_locations.iter().enumerate() {
        let storage_url = format!("{}/chunks/{}", location.storage_node_url, filepath);

        tracing::debug!(
            "Attempt {} of {}: Fetching from storage node {}",
            attempt + 1,
            shuffled_locations.len(),
            location.storage_node_url
        );

        let request = super::helpers::create_signed_request(
            client,
            reqwest::Method::GET,
            &storage_url,
            Vec::new(),
        );

        match request.send().await {
            Ok(response) if response.status().is_success() => {
                tracing::info!(
                    "Successfully fetched file from storage node {} on attempt {}",
                    location.storage_node_url,
                    attempt + 1
                );

                let mut http_response = HttpResponse::Ok();

                // Forward content-type
                if let Some(content_type) = response.headers().get("content-type") {
                    http_response.insert_header(("content-type", content_type.clone()));
                }

                // Add cache headers for public files
                http_response.insert_header(("cache-control", "public, max-age=31536000, immutable"));

                // Stream the file
                use futures_util::TryStreamExt;
                let stream = response.bytes_stream().map_err(|e| {
                    std::io::Error::new(std::io::ErrorKind::Other, e)
                });
                return http_response.streaming(stream);
            }
            Ok(response) => {
                tracing::warn!(
                    "Storage node {} returned error status {} on attempt {}",
                    location.storage_node_url,
                    response.status(),
                    attempt + 1
                );
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to contact storage node {} on attempt {}: {}",
                    location.storage_node_url,
                    attempt + 1,
                    e
                );
            }
        }
    }

    error!("All {} storage nodes failed for file: {}", shuffled_locations.len(), filepath);
    HttpResponse::ServiceUnavailable().body("File temporarily unavailable")
}
