use actix_web::{web, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use tracing::{error, info, warn};
use std::sync::Arc;

use crate::config::AppConfig;
use crate::transform::{TransformParams, ImageProcessor};
use crate::metrics::EdgeMetrics;
use crate::stale_cache::{StaleCacheManager, CacheStatus};

/// Response from origin API when resolving a short link
#[derive(Debug, Deserialize, Serialize)]
struct ShortLinkResolution {
    file_id: i32,
    checksum: String,
    filename: String,
    content_type: String,
    visibility: i32,
}

/// Resolve a short URL slug to file metadata by calling origin API
async fn resolve_slug_with_origin(
    slug: &str,
    origin_url: &str,
    admin_token: &str,
) -> Result<ShortLinkResolution, String> {
    let client = reqwest::Client::new();
    let url = format!("{}/api/short-links/resolve/{}", origin_url, slug);

    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", admin_token))
        .send()
        .await
        .map_err(|e| format!("Failed to connect to origin: {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        return Err(format!("Origin returned status: {}", status));
    }

    let resolution: ShortLinkResolution = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse origin response: {}", e))?;

    Ok(resolution)
}

/// Handle short URL requests at the edge
/// This allows short URLs to benefit from edge caching and transformations
///
/// Flow:
/// 1. Extract slug from URL path
/// 2. Call origin API to resolve slug → file metadata
/// 3. Check if transformations are requested
/// 4. Fetch file from storage (via existing /media handler logic)
/// 5. Apply transformations if needed
/// 6. Cache at edge
/// 7. Serve with Content-Disposition: inline
pub async fn resolve_short_link(
    slug: web::Path<String>,
    req: HttpRequest,
    config: web::Data<Arc<AppConfig>>,
    metrics: web::Data<Arc<EdgeMetrics>>,
    stale_cache: web::Data<Arc<StaleCacheManager>>,
) -> HttpResponse {
    let slug = slug.into_inner();

    info!("Resolving short URL: /s/{}", slug);

    // Get origin URL and admin token from config/env
    let origin_url = std::env::var("ORIGIN_URL").unwrap_or_else(|_| "http://localhost:8080".to_string());
    let admin_token = std::env::var("ADMIN_TOKEN").unwrap_or_else(|_| "admin_secret_token".to_string());

    // Resolve slug with origin API
    let resolution = match resolve_slug_with_origin(&slug, &origin_url, &admin_token).await {
        Ok(res) => res,
        Err(e) => {
            error!("Failed to resolve short URL '{}': {}", slug, e);
            if e.contains("404") || e.contains("Not Found") {
                return HttpResponse::NotFound().body("Short URL not found");
            } else if e.contains("410") || e.contains("Gone") {
                return HttpResponse::Gone().body("Short URL has expired");
            } else if e.contains("403") || e.contains("Forbidden") {
                return HttpResponse::Forbidden().body("Access denied");
            }
            return HttpResponse::InternalServerError().body("Failed to resolve short URL");
        }
    };

    info!("Resolved /s/{} → file {} ({})", slug, resolution.file_id, resolution.checksum);

    // Parse transformation parameters from query string
    let query_string = req.query_string();
    let transform_params = TransformParams::from_query(query_string);

    // Determine if this is an image that can be transformed
    let is_image = resolution.content_type.starts_with("image/");
    let has_transformations = transform_params.has_transformations();

    // Build cache key for this specific short URL + transformations
    let cache_key = if has_transformations && is_image {
        format!("s_{}?{}", slug, transform_params.cache_key())
    } else {
        format!("s_{}", slug)
    };

    // Check edge cache first
    let cache_path = config.cache_dir.join(&cache_key);
    let cache_status = stale_cache.check_status(&cache_key, &cache_path);

    match cache_status {
        CacheStatus::Fresh => {
            info!("Cache HIT for short URL /s/{} ({})", slug, cache_key);
            metrics.record_cache_hit();

            // Serve from cache
            if let Ok(file_bytes) = tokio::fs::read(&cache_path).await {
                let content_type = if has_transformations && is_image {
                    ImageProcessor::mime_type_for_format(&transform_params.f)
                } else {
                    &resolution.content_type
                };

                return HttpResponse::Ok()
                    .content_type(content_type)
                    .insert_header(("Content-Disposition", format!("inline; filename=\"{}\"", resolution.filename)))
                    .insert_header(("Cache-Control", "public, max-age=31536000, immutable"))
                    .insert_header(("X-Cache", "HIT"))
                    .body(file_bytes);
            }
        }
        _ => {
            info!("Cache MISS for short URL /s/{} ({})", slug, cache_key);
            metrics.record_cache_miss();
        }
    }

    // Fetch original file from storage
    // Use the existing storage fetching logic (with latency-based selection)
    let storage_nodes: Vec<String> = std::env::var("STORAGE_NODES")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if storage_nodes.is_empty() {
        error!("No storage nodes configured");
        return HttpResponse::InternalServerError().body("Storage not configured");
    }

    // Try each storage node until we find the file
    let client = reqwest::Client::new();
    let mut original_bytes = None;

    for storage_url in &storage_nodes {
        let url = format!("{}/chunks/{}", storage_url, resolution.checksum);

        match client.get(&url).send().await {
            Ok(response) if response.status().is_success() => {
                match response.bytes().await {
                    Ok(bytes) => {
                        info!("Fetched file from storage: {}", storage_url);
                        original_bytes = Some(bytes.to_vec());
                        break;
                    }
                    Err(e) => {
                        warn!("Failed to read bytes from {}: {}", storage_url, e);
                        continue;
                    }
                }
            }
            Ok(response) => {
                warn!("Storage {} returned {}", storage_url, response.status());
                continue;
            }
            Err(e) => {
                warn!("Failed to fetch from {}: {}", storage_url, e);
                continue;
            }
        }
    }

    let original_bytes = match original_bytes {
        Some(bytes) => bytes,
        None => {
            error!("File not found on any storage node: {}", resolution.checksum);
            return HttpResponse::NotFound().body("File not found on storage");
        }
    };

    // Apply transformations if requested and file is an image
    let (final_bytes, content_type) = if has_transformations && is_image {
        match ImageProcessor::process(&original_bytes, &transform_params, None) {
            Ok(processed) => {
                let mime = ImageProcessor::mime_type_for_format(&transform_params.f);
                info!("Transformed image for /s/{}: {} → {}", slug, original_bytes.len(), processed.len());
                (processed, mime.to_string())
            }
            Err(e) => {
                error!("Transformation failed for /s/{}: {}", slug, e);
                // Fall back to serving original
                (original_bytes, resolution.content_type.clone())
            }
        }
    } else {
        (original_bytes, resolution.content_type.clone())
    };

    // Cache the result
    if let Some(parent) = cache_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }

    if let Err(e) = tokio::fs::write(&cache_path, &final_bytes).await {
        warn!("Failed to cache short URL /s/{}: {}", slug, e);
    } else {
        stale_cache.register_cache(cache_key.clone(), cache_path.clone());
        info!("Cached short URL /s/{} ({} bytes)", slug, final_bytes.len());
    }

    // Serve the file
    HttpResponse::Ok()
        .content_type(content_type)
        .insert_header(("Content-Disposition", format!("inline; filename=\"{}\"", resolution.filename)))
        .insert_header(("Cache-Control", "public, max-age=31536000, immutable"))
        .insert_header(("X-Cache", "MISS"))
        .body(final_bytes)
}
