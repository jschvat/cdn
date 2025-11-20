mod announcement;
mod coalescer;
mod compression;
mod config;
mod health;
mod latency;
mod metrics;
mod prefetch;
mod short_links;
mod stale_cache;
mod transform;

use actix_web::http::header::{CONTENT_ENCODING, CONTENT_TYPE};
use actix_web::{web, App, HttpRequest, HttpResponse, HttpServer, Responder};
use std::sync::Arc;
use tokio::fs::{self, File as TokioFile};
use tokio::io::AsyncWriteExt;
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, EnvFilter};

use coalescer::RequestCoalescer;
use compression::{compress_if_beneficial, select_compression};
use config::AppConfig;
use health::HealthMonitor;
use latency::LatencyMonitor;
use metrics::EdgeMetrics;
use prefetch::PrefetchWorker;
use stale_cache::{CacheStatus, StaleCacheManager};
use transform::{ImageProcessor, TransformParams};

async fn get_file(
    req: HttpRequest,
    config: web::Data<Arc<AppConfig>>,
    metrics: web::Data<Arc<EdgeMetrics>>,
    stale_cache: web::Data<Arc<StaleCacheManager>>,
    coalescer: web::Data<Arc<RequestCoalescer>>,
) -> impl Responder {
    let path = req.match_info().query("tail");

    // Sanitize path to prevent directory traversal
    if path.contains("..") || path.starts_with('/') {
        return HttpResponse::BadRequest().body("Invalid path");
    }

    // Parse transformation parameters from query string
    let query_string = req.query_string();
    let transform_params = if !query_string.is_empty() {
        TransformParams::from_query(query_string)
    } else {
        TransformParams {
            w: None,
            h: None,
            f: None,
            q: None,
            fit: None,
            ar: None,
        }
    };

    // Check if transformations are requested
    // We'll determine if it's an image by checking the file's content-type after fetching
    if transform_params.has_transformations() {
        // Handle potential on-demand transformation
        let latency_monitor = req.app_data::<web::Data<Arc<LatencyMonitor>>>()
            .expect("LatencyMonitor not found in app_data");
        return handle_transformed_image(
            &req, config, metrics, stale_cache, coalescer,
            latency_monitor.clone(),
            path, transform_params
        ).await;
    }

    // No transformations - serve original file normally
    let cache_path = config.cache_dir.join(path);

    // Check cache status (fresh/stale/miss)
    let cache_status = stale_cache.check_status(path, &cache_path);

    match cache_status {
        CacheStatus::Fresh => {
            // Cache HIT - serve immediately
            info!("Cache HIT (fresh) for: {}", path);
            metrics.record_cache_hit();
            serve_cached_file(&req, &cache_path, path, &stale_cache).await
        }

        CacheStatus::StaleButServable => {
            // Stale-While-Revalidate: serve stale content immediately,
            // revalidate in background
            info!("Cache HIT (stale, revalidating) for: {}", path);
            metrics.record_cache_hit();

            // Trigger background revalidation
            let config_clone = config.clone();
            let path_string = path.to_string();
            let cache_path_clone = cache_path.clone();

            stale_cache.revalidate_in_background(path_string.clone(), || async move {
                let origin_fetch_url = format!("{}/media/{}", config_clone.origin_url, path_string);
                let client = config_clone.get_http_client();

                match client.get(&origin_fetch_url).send().await {
                    Ok(response) if response.status().is_success() => {
                        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                        fs::write(&cache_path_clone, &bytes).await.map_err(|e| e.to_string())?;
                        info!("Background revalidation completed for: {}", path_string);
                        Ok(())
                    }
                    Ok(response) => Err(format!("Origin returned: {}", response.status())),
                    Err(e) => Err(format!("Origin fetch failed: {}", e)),
                }
            });

            // Serve stale content immediately (zero latency!)
            serve_cached_file(&req, &cache_path, path, &stale_cache).await
        }

        CacheStatus::TooStale | CacheStatus::Miss => {
            // Cache MISS or too stale - fetch from origin with coalescing
            info!("Cache MISS for: {}", path);
            metrics.record_cache_miss();

            fetch_with_coalescing(&config, &coalescer, &stale_cache, path, &req, &cache_path).await
        }
    }
}

/// Handle on-demand image transformation
async fn handle_transformed_image(
    req: &HttpRequest,
    config: web::Data<Arc<AppConfig>>,
    metrics: web::Data<Arc<EdgeMetrics>>,
    stale_cache: web::Data<Arc<StaleCacheManager>>,
    _coalescer: web::Data<Arc<RequestCoalescer>>,
    latency_monitor: web::Data<Arc<LatencyMonitor>>,
    path: &str,
    transform_params: TransformParams,
) -> HttpResponse {
    // Create cache key for transformed variant
    let cache_key = format!("{}?{}", path, transform_params.cache_key());
    let variant_cache_path = config.cache_dir.join(&cache_key);

    info!("Transformation requested for {}: {:?}", path, transform_params);

    // Check if transformed variant is already cached
    let cache_status = stale_cache.check_status(&cache_key, &variant_cache_path);

    match cache_status {
        CacheStatus::Fresh => {
            info!("Transformed variant cache HIT (fresh): {}", cache_key);
            metrics.record_cache_hit();
            return serve_cached_file(req, &variant_cache_path, &cache_key, &stale_cache).await;
        }
        _ => {}
    }

    // Cache miss - need to generate variant
    info!("Transformed variant cache MISS, generating: {}", cache_key);
    metrics.record_cache_miss();

    // Fetch original image from origin
    let original_path = config.cache_dir.join(path);
    let original_bytes = if original_path.exists() {
        // Original is cached locally
        match fs::read(&original_path).await {
            Ok(bytes) => bytes,
            Err(e) => {
                error!("Failed to read cached original: {}", e);
                return HttpResponse::InternalServerError().finish();
            }
        }
    } else {
        // Fetch original from origin
        let origin_url = format!("{}/media/{}", config.origin_url, path);
        let client = config.get_http_client();

        match client.get(&origin_url).send().await {
            Ok(response) if response.status().is_success() => {
                match response.bytes().await {
                    Ok(bytes) => {
                        // Cache the original
                        if let Some(parent) = original_path.parent() {
                            let _ = fs::create_dir_all(parent).await;
                        }
                        let _ = fs::write(&original_path, &bytes).await;
                        bytes.to_vec()
                    }
                    Err(e) => {
                        error!("Failed to read origin response: {}", e);
                        return HttpResponse::InternalServerError().finish();
                    }
                }
            }
            Ok(response) => {
                warn!("Origin returned non-success: {}", response.status());
                return HttpResponse::build(response.status()).finish();
            }
            Err(e) => {
                error!("Failed to fetch from origin: {}", e);
                return HttpResponse::BadGateway().finish();
            }
        }
    };

    // Detect if this is actually an image by trying to decode it
    let is_valid_image = image::ImageReader::new(std::io::Cursor::new(&original_bytes))
        .with_guessed_format()
        .map(|reader| reader.decode().is_ok())
        .unwrap_or(false);

    if !is_valid_image {
        warn!("Transformation requested for non-image file: {}", path);
        return HttpResponse::BadRequest().body("Transformations can only be applied to image files");
    }

    // Process the image
    let processed_bytes = match ImageProcessor::process(&original_bytes, &transform_params, None) {
        Ok(bytes) => bytes,
        Err(e) => {
            error!("Image processing failed: {}", e);
            return HttpResponse::InternalServerError().body(format!("Image processing failed: {}", e));
        }
    };

    // Cache the processed variant locally
    if let Some(parent) = variant_cache_path.parent() {
        let _ = fs::create_dir_all(parent).await;
    }

    if let Err(e) = fs::write(&variant_cache_path, &processed_bytes).await {
        error!("Failed to cache processed variant: {}", e);
    } else {
        stale_cache.register_cache(cache_key.clone(), variant_cache_path.clone());
        info!("Cached processed variant: {}", cache_key);
    }

    // Send processed variant to nearest storage server for caching
    // This runs in background so we don't block the response
    let config_clone = config.clone();
    let processed_clone = processed_bytes.clone();
    let cache_key_clone = cache_key.clone();
    let latency_clone = latency_monitor.clone();
    tokio::spawn(async move {
        if let Err(e) = send_variant_to_storage(&config_clone, &cache_key_clone, processed_clone, &latency_clone).await {
            warn!("Failed to send variant to storage: {}", e);
        }
    });

    // Serve the processed image
    let mime_type = ImageProcessor::mime_type_for_format(&transform_params.f);

    // Apply compression if beneficial
    let compression = select_compression(req.headers(), Some(mime_type), processed_bytes.len());
    let (compressed_data, final_compression, was_compressed) =
        compress_if_beneficial(&processed_bytes, compression);

    let mut response = HttpResponse::Ok();
    response.insert_header((CONTENT_TYPE, mime_type));
    response.insert_header(("Content-Disposition", "inline"));

    if was_compressed {
        response.insert_header((CONTENT_ENCODING, final_compression.as_str()));
    }

    response.body(compressed_data)
}

/// Send processed variant to nearest storage server for caching
/// Uses latency-based selection to choose the fastest storage node
async fn send_variant_to_storage(
    config: &AppConfig,
    cache_key: &str,
    data: Vec<u8>,
    latency_monitor: &Arc<LatencyMonitor>,
) -> Result<(), String> {
    let storage_nodes: Vec<String> = std::env::var("STORAGE_NODES")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if storage_nodes.is_empty() {
        return Ok(()); // No storage nodes configured
    }

    // Select nearest storage node based on latency
    let storage_url = if storage_nodes.len() > 1 {
        match latency_monitor.select_nearest_storage(&storage_nodes).await {
            Some((url, latency)) => {
                info!("Selected storage {} ({}ms latency) for variant {}", url, latency, cache_key);
                url
            }
            None => {
                warn!("Latency-based selection failed, using first storage node");
                storage_nodes[0].clone()
            }
        }
    } else {
        storage_nodes[0].clone()
    };

    let upload_url = format!("{}/variants/{}", storage_url, cache_key);

    let client = config.get_http_client();
    match client.put(&upload_url)
        .body(data)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            info!("Successfully sent variant to storage: {} -> {}", cache_key, storage_url);
            Ok(())
        }
        Ok(response) => {
            Err(format!("Storage returned: {}", response.status()))
        }
        Err(e) => {
            Err(format!("Failed to send to storage: {}", e))
        }
    }
}

/// Serve cached file with compression
async fn serve_cached_file(
    req: &HttpRequest,
    cache_path: &std::path::Path,
    path: &str,
    stale_cache: &Arc<StaleCacheManager>,
) -> HttpResponse {
    // Read cached file
    let data = match fs::read(cache_path).await {
        Ok(d) => d,
        Err(e) => {
            error!("Failed to read cached file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Detect content type
    let content_type = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();

    // Select compression based on client headers and content
    let compression = select_compression(req.headers(), Some(&content_type), data.len());

    // Apply compression if beneficial
    let (compressed_data, final_compression, was_compressed) =
        compress_if_beneficial(&data, compression);

    // Register with stale cache manager
    stale_cache.register_cache(path.to_string(), cache_path.to_path_buf());

    // Build response
    let mut response = HttpResponse::Ok();
    response.insert_header((CONTENT_TYPE, content_type.as_str()));

    if was_compressed {
        response.insert_header((CONTENT_ENCODING, final_compression.as_str()));
    }

    response.body(compressed_data)
}

/// Fetch from origin with request coalescing
async fn fetch_with_coalescing(
    config: &Arc<AppConfig>,
    coalescer: &Arc<RequestCoalescer>,
    stale_cache: &Arc<StaleCacheManager>,
    path: &str,
    req: &HttpRequest,
    cache_path: &std::path::Path,
) -> HttpResponse {
    let config_clone = config.clone();
    let path_string = path.to_string();
    let cache_path_clone = cache_path.to_path_buf();
    let path_string_clone = path_string.clone();

    // Use coalescer to prevent thundering herd
    let result = coalescer
        .coalesce(&path_string, || async move {
            let origin_fetch_url = format!("{}/media/{}", config_clone.origin_url, path_string_clone);
            let client = config_clone.get_http_client();

            match client.get(&origin_fetch_url).send().await {
                Ok(response) if response.status().is_success() => {
                    let bytes = response.bytes().await.map_err(|e| e.to_string())?;

                    // Create parent directories
                    if let Some(parent) = cache_path_clone.parent() {
                        fs::create_dir_all(parent)
                            .await
                            .map_err(|e| format!("Failed to create cache dir: {}", e))?;
                    }

                    // Write to cache
                    fs::write(&cache_path_clone, &bytes)
                        .await
                        .map_err(|e| format!("Failed to write cache: {}", e))?;

                    Ok(bytes.to_vec())
                }
                Ok(response) => Err(format!("Origin returned: {}", response.status())),
                Err(e) => Err(format!("Origin fetch failed: {}", e)),
            }
        })
        .await;

    match result {
        Ok(data_arc) => {
            let data = (*data_arc).clone();

            // Register with stale cache manager
            stale_cache.register_cache(path.to_string(), cache_path.to_path_buf());

            // Detect content type
            let content_type = mime_guess::from_path(path)
                .first_or_octet_stream()
                .to_string();

            // Select compression
            let compression = select_compression(req.headers(), Some(&content_type), data.len());

            // Apply compression if beneficial
            let (compressed_data, final_compression, was_compressed) =
                compress_if_beneficial(&data, compression);

            // Build response
            let mut response = HttpResponse::Ok();
            response.insert_header((CONTENT_TYPE, content_type.as_str()));

            if was_compressed {
                response.insert_header((CONTENT_ENCODING, final_compression.as_str()));
            }

            response.body(compressed_data)
        }
        Err(e) => {
            error!("Failed to fetch from origin: {}", e);
            HttpResponse::BadGateway().finish()
        }
    }
}

async fn fetch_and_cache_from_origin(
    config: &AppConfig,
    path: &str,
    req: &HttpRequest,
) -> HttpResponse {
    let origin_fetch_url = format!("{}/media/{}", config.origin_url, path);

    let client = config.get_http_client();
    let mut origin_response = match client.get(&origin_fetch_url).send().await {
        Ok(res) => res,
        Err(e) => {
            error!("Failed to fetch from origin: {}", e);
            return HttpResponse::BadGateway().finish();
        }
    };

    if !origin_response.status().is_success() {
        return HttpResponse::build(origin_response.status()).finish();
    }

    let cache_path = config.cache_dir.join(path);

    // Create parent directories
    if let Some(parent) = cache_path.parent() {
        if let Err(e) = fs::create_dir_all(parent).await {
            error!("Failed to create cache directory: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    }

    // Create cache file
    let mut file = match TokioFile::create(&cache_path).await {
        Ok(f) => f,
        Err(e) => {
            error!("Failed to create cache file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Stream response while writing to cache
    use actix_web::web::Bytes;
    use futures_util::StreamExt;
    use std::io::Error as IoError;

    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, IoError>>(16);

    tokio::spawn(async move {
        let mut stream = origin_response.bytes_stream();
        while let Some(chunk_result) = stream.next().await {
            match chunk_result {
                Ok(bytes) => {
                    // Write to cache file
                    if file.write_all(&bytes).await.is_err() {
                        let _ = fs::remove_file(&cache_path).await;
                        break;
                    }
                    // Send to response stream
                    if tx.send(Ok(bytes)).await.is_err() {
                        let _ = fs::remove_file(&cache_path).await;
                        break;
                    }
                }
                Err(e) => {
                    let io_err = IoError::new(std::io::ErrorKind::Other, e.to_string());
                    let _ = tx.send(Err(io_err)).await;
                    let _ = fs::remove_file(&cache_path).await;
                    break;
                }
            }
        }
    });

    use futures_util::TryStreamExt;
    let body_stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map_err(actix_web::error::ErrorInternalServerError);

    HttpResponse::Ok().streaming(body_stream)
}

/// Handle cache invalidation requests from origin
async fn invalidate_cache(
    req: HttpRequest,
    config: web::Data<Arc<AppConfig>>,
    path: web::Json<String>,
) -> impl Responder {
    // Verify admin token
    let auth_header = req.headers().get("Authorization").and_then(|h| h.to_str().ok());
    if auth_header != Some(&format!("Bearer {}", config.admin_token)) {
        return HttpResponse::Unauthorized().finish();
    }

    let cache_path = config.cache_dir.join(path.as_str());
    info!("Invalidating cache for: {:?}", cache_path);

    if let Err(e) = fs::remove_file(&cache_path).await {
        if e.kind() != std::io::ErrorKind::NotFound {
            error!("Failed to invalidate cache file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    }

    HttpResponse::Ok().finish()
}

/// Handle proactive file push from origin
async fn push_file(
    req: HttpRequest,
    config: web::Data<Arc<AppConfig>>,
    path: web::Path<String>,
    body: web::Bytes,
) -> impl Responder {
    // Verify admin token
    let auth_header = req.headers().get("Authorization").and_then(|h| h.to_str().ok());
    if auth_header != Some(&format!("Bearer {}", config.admin_token)) {
        return HttpResponse::Unauthorized().finish();
    }

    let file_path = path.into_inner();
    let cache_path = config.cache_dir.join(&file_path);

    info!("Receiving pushed file: {}", file_path);

    // Create parent directories
    if let Some(parent) = cache_path.parent() {
        if let Err(e) = fs::create_dir_all(parent).await {
            error!("Failed to create cache directory: {}", e);
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "Failed to create directory"
            }));
        }
    }

    // Write file to cache
    if let Err(e) = fs::write(&cache_path, &body).await {
        error!("Failed to write pushed file: {}", e);
        return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "Failed to write file"
        }));
    }

    info!("Successfully cached pushed file: {}", file_path);
    HttpResponse::Ok().json(serde_json::json!({
        "status": "cached",
        "path": file_path
    }))
}

/// Health check endpoint
async fn health_check(
    config: web::Data<Arc<AppConfig>>,
    metrics: web::Data<Arc<EdgeMetrics>>,
) -> impl Responder {
    let cache_size = get_dir_size(&config.cache_dir).await;
    let stats = metrics.get_stats();

    HttpResponse::Ok().json(serde_json::json!({
        "status": "healthy",
        "edge_id": config.edge_id,
        "geo_location": config.geo_location,
        "cache_size_bytes": cache_size,
        "cache_max_bytes": config.cache_max_size_bytes,
        "cache_usage_percent": (cache_size as f64 / config.cache_max_size_bytes as f64 * 100.0),
        "cache_hits": stats.cache_hits,
        "cache_misses": stats.cache_misses,
        "cache_hit_rate": stats.cache_hit_rate(),
        "uptime_seconds": stats.uptime_seconds(),
    }))
}

/// Get metrics endpoint
async fn get_metrics(metrics: web::Data<Arc<EdgeMetrics>>) -> impl Responder {
    let stats = metrics.get_stats();
    HttpResponse::Ok().json(stats)
}

/// Calculate directory size recursively
fn get_dir_size(
    path: &std::path::Path,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = u64> + Send + '_>> {
    Box::pin(async move {
        let mut total_size = 0;
        let mut dir = match fs::read_dir(path).await {
            Ok(dir) => dir,
            Err(_) => return 0,
        };

        while let Some(entry) = dir.next_entry().await.ok().flatten() {
            let path = entry.path();
            if path.is_dir() {
                total_size += get_dir_size(&path).await;
            } else if let Ok(metadata) = entry.metadata().await {
                total_size += metadata.len();
            }
        }

        total_size
    })
}

/// Cache cleanup worker - runs periodically to enforce cache size limits
async fn run_cache_cleanup_worker(config: Arc<AppConfig>) {
    info!("Cache cleanup worker started");
    loop {
        tokio::time::sleep(config.cache_cleanup_interval).await;
        let cache_size = get_dir_size(&config.cache_dir).await;

        if cache_size > config.cache_max_size_bytes {
            info!(
                "Cache size ({} bytes) exceeds max ({} bytes), cleaning up...",
                cache_size, config.cache_max_size_bytes
            );

            if let Err(e) = cleanup_old_cache_files(&config).await {
                error!("Cache cleanup failed: {}", e);
            }
        }
    }
}

/// Remove oldest cache files until size is under limit
async fn cleanup_old_cache_files(config: &AppConfig) -> Result<(), String> {
    let mut dir = fs::read_dir(&config.cache_dir)
        .await
        .map_err(|e| format!("Failed to read cache dir: {}", e))?;

    let mut entries = Vec::new();
    while let Some(entry) = dir.next_entry().await.ok().flatten() {
        entries.push(entry);
    }

    // Collect metadata with modification time
    let mut entries_with_time: Vec<(tokio::fs::DirEntry, Option<u64>)> = Vec::new();
    for entry in entries {
        let time = entry
            .metadata()
            .await
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        entries_with_time.push((entry, time));
    }

    // Sort by modification time (oldest first)
    entries_with_time.sort_by_key(|(_, time)| *time);

    let target_size = (config.cache_max_size_bytes as f64 * 0.8) as u64; // Clean to 80% of max
    let mut current_size = get_dir_size(&config.cache_dir).await;
    let mut freed_space = 0;

    for (entry, _) in entries_with_time {
        if current_size <= target_size {
            break;
        }
        if let Ok(metadata) = entry.metadata().await {
            let file_size = metadata.len();
            if fs::remove_file(entry.path()).await.is_ok() {
                freed_space += file_size;
                current_size -= file_size;
            }
        }
    }

    info!("Cache cleanup finished, freed {} bytes", freed_space);
    Ok(())
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Initialize logging
    let subscriber = fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .finish();
    if let Err(e) = tracing::subscriber::set_global_default(subscriber) {
        eprintln!("Failed to initialise tracing subscriber: {e}");
    }

    // Load configuration
    let config = Arc::new(AppConfig::from_env());
    fs::create_dir_all(&config.cache_dir).await?;

    info!("Starting edge server...");
    info!("Edge ID: {}", config.edge_id);
    info!("Origin URL: {}", config.origin_url);
    info!("Cache directory: {:?}", config.cache_dir);
    if let Some(ref geo) = config.geo_location {
        info!("Geographic location: {}", geo);
    }

    // Initialize metrics
    let metrics = Arc::new(EdgeMetrics::new());

    // Initialize stale cache manager (1 hour TTL, 2 hours stale-while-revalidate window)
    let stale_cache = Arc::new(StaleCacheManager::new(
        3600,  // 1 hour fresh
        7200,  // 2 hours stale-while-revalidate
    ));

    // Initialize request coalescer
    let coalescer = Arc::new(RequestCoalescer::new());

    // Initialize latency monitor (5 min cache TTL)
    let latency_monitor = Arc::new(LatencyMonitor::new(300));

    // Start latency monitoring worker for storage nodes
    let storage_nodes: Vec<String> = std::env::var("STORAGE_NODES")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if !storage_nodes.is_empty() {
        info!("Starting latency monitor for {} storage nodes", storage_nodes.len());
        let latency_worker = latency_monitor.clone();
        tokio::spawn(async move {
            latency_worker.run_refresh_worker(storage_nodes, 60).await; // Refresh every 60s
        });
    }

    // Start cache cleanup worker
    let cleanup_config = config.clone();
    tokio::spawn(run_cache_cleanup_worker(cleanup_config));

    // Start stale cache cleanup worker
    let stale_cleanup = stale_cache.clone();
    tokio::spawn(async move {
        info!("Stale cache cleanup worker started");
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await; // Every 5 minutes
            stale_cleanup.cleanup_expired();
        }
    });

    // Start health monitor
    if config.health_check_interval_s > 0 {
        let health_monitor = HealthMonitor::new(config.clone(), metrics.clone());
        tokio::spawn(async move {
            health_monitor.run().await;
        });
    }

    // Start prefetch worker
    if config.enable_prefetch {
        let prefetch_worker = PrefetchWorker::new(config.clone());
        tokio::spawn(async move {
            prefetch_worker.run().await;
        });
    }

    // Setup service announcement/discovery
    let registry_url = std::env::var("REGISTRY_URL")
        .unwrap_or_else(|_| config.origin_url.clone());
    let hostname = std::env::var("HOSTNAME").unwrap_or_else(|_| {
        hostname::get()
            .ok()
            .and_then(|h| h.into_string().ok())
            .unwrap_or_else(|| "localhost".to_string())
    });
    let service_url = format!("http://{}:{}", hostname, config.port);

    let mut metadata = std::collections::HashMap::new();
    metadata.insert("edge_id".to_string(), config.edge_id.clone());
    metadata.insert("cache_dir".to_string(), config.cache_dir.display().to_string());
    if let Some(ref geo) = config.geo_location {
        metadata.insert("geo_location".to_string(), geo.clone());
    }

    // GeoDNS metadata for dynamic service discovery
    if let Some(ref region) = config.region {
        metadata.insert("region".to_string(), region.clone());
    }
    if let Some(ref countries) = config.countries {
        metadata.insert("countries".to_string(), countries.clone());
    }
    if let Some(ref ip) = config.public_ip {
        metadata.insert("ip".to_string(), ip.clone());
    }
    if let Some(priority) = config.priority {
        metadata.insert("priority".to_string(), priority.to_string());
    }

    let announcer = announcement::ServiceAnnouncer::new(
        registry_url.clone(),
        announcement::ServiceType::Edge,
        service_url.clone(),
        hostname.clone(),
        config.port,
        metadata,
    );

    // Start heartbeat loop
    announcer.start_heartbeat_loop();
    info!("Service announcer started (registry: {}, service: {})", registry_url, service_url);

    // Start HTTP server
    let port = config.port;
    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(config.clone()))
            .app_data(web::Data::new(metrics.clone()))
            .app_data(web::Data::new(stale_cache.clone()))
            .app_data(web::Data::new(coalescer.clone()))
            .app_data(web::Data::new(latency_monitor.clone()))
            .route("/media/{tail:.*}", web::get().to(get_file))
            .route("/s/{slug}", web::get().to(short_links::resolve_short_link))
            .route("/cache-invalidate", web::post().to(invalidate_cache))
            .route("/push-file/{tail:.*}", web::put().to(push_file))
            .route("/health", web::get().to(health_check))
            .route("/metrics", web::get().to(get_metrics))
    })
    .bind(format!("0.0.0.0:{}", port))?
    .run()
    .await
}
