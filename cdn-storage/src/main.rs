use actix_web::{
    web, App, HttpResponse, HttpServer, Responder,
};
use chrono::{DateTime, Utc};
use dotenv::dotenv;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::env;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::fs::{self, File as TokioFile};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, EnvFilter};

#[derive(Clone)]
struct AppConfig {
    storage_dir: PathBuf,
    metrics: Arc<Mutex<Metrics>>,
    start_time: DateTime<Utc>,
}

#[derive(Default, Clone)]
struct Metrics {
    total_requests: u64,
    total_bytes_stored: u64,
    total_bytes_served: u64,
    put_requests: u64,
    get_requests: u64,
    delete_requests: u64,
    errors: u64,
}

#[derive(Serialize)]
struct HealthResponse {
    status: String,
    uptime_seconds: i64,
    disk_total_bytes: u64,
    disk_available_bytes: u64,
    disk_used_bytes: u64,
    disk_usage_percent: f64,
    file_count: u64,
}

#[derive(Serialize)]
struct MetricsResponse {
    total_requests: u64,
    total_bytes_stored: u64,
    total_bytes_served: u64,
    put_requests: u64,
    get_requests: u64,
    delete_requests: u64,
    errors: u64,
    uptime_seconds: i64,
}

async fn health(config: web::Data<AppConfig>) -> impl Responder {
    // Get disk stats
    let (disk_total, disk_available, disk_used, disk_usage_percent) =
        match get_disk_stats(&config.storage_dir) {
            Ok(stats) => stats,
            Err(e) => {
                error!("Failed to get disk stats: {}", e);
                return HttpResponse::InternalServerError()
                    .json(serde_json::json!({"error": "Failed to get disk stats"}));
            }
        };

    // Count files
    let file_count = match count_files(&config.storage_dir).await {
        Ok(count) => count,
        Err(e) => {
            warn!("Failed to count files: {}", e);
            0
        }
    };

    // Determine health status
    let status = if disk_usage_percent > 95.0 {
        "unhealthy"
    } else if disk_usage_percent > 85.0 {
        "degraded"
    } else {
        "healthy"
    };

    let uptime = Utc::now().signed_duration_since(config.start_time);

    let response = HealthResponse {
        status: status.to_string(),
        uptime_seconds: uptime.num_seconds(),
        disk_total_bytes: disk_total,
        disk_available_bytes: disk_available,
        disk_used_bytes: disk_used,
        disk_usage_percent,
        file_count,
    };

    // Return 507 if insufficient storage
    if disk_usage_percent > 95.0 {
        HttpResponse::InsufficientStorage().json(response)
    } else {
        HttpResponse::Ok().json(response)
    }
}

async fn metrics(config: web::Data<AppConfig>) -> impl Responder {
    let metrics = config.metrics.lock().unwrap().clone();
    let uptime = Utc::now().signed_duration_since(config.start_time);

    let response = MetricsResponse {
        total_requests: metrics.total_requests,
        total_bytes_stored: metrics.total_bytes_stored,
        total_bytes_served: metrics.total_bytes_served,
        put_requests: metrics.put_requests,
        get_requests: metrics.get_requests,
        delete_requests: metrics.delete_requests,
        errors: metrics.errors,
        uptime_seconds: uptime.num_seconds(),
    };

    HttpResponse::Ok().json(response)
}

async fn put_chunk(
    checksum: web::Path<String>,
    mut payload: web::Payload,
    config: web::Data<AppConfig>,
) -> impl Responder {
    use futures_util::StreamExt;

    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_requests += 1;
        metrics.put_requests += 1;
    }

    let checksum_str = checksum.into_inner();

    // Validate checksum format (should be 64 hex chars for SHA256)
    if checksum_str.len() != 64 || !checksum_str.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.errors += 1;
        return HttpResponse::BadRequest().body("Invalid checksum format");
    }

    let file_path = config.storage_dir.join(&checksum_str);

    // Check if file already exists
    if file_path.exists() {
        info!("Chunk already exists: {}", checksum_str);
        return HttpResponse::Ok().finish();
    }

    // Check disk space before accepting upload
    if let Ok((_, available, _, usage)) = get_disk_stats(&config.storage_dir) {
        if usage > 95.0 || available < 100 * 1024 * 1024 { // Less than 100MB available
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            return HttpResponse::InsufficientStorage().body("Storage node is full");
        }
    }

    if let Some(parent) = file_path.parent() {
        if !parent.exists() {
            if let Err(e) = fs::create_dir_all(parent).await {
                error!("Failed to create storage directory: {}", e);
                let mut metrics = config.metrics.lock().unwrap();
                metrics.errors += 1;
                return HttpResponse::InternalServerError().finish();
            }
        }
    }

    let mut file = match TokioFile::create(&file_path).await {
        Ok(f) => f,
        Err(e) => {
            error!("Failed to create chunk file: {}", e);
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            return HttpResponse::InternalServerError().finish();
        }
    };

    let mut hasher = Sha256::new();
    let mut total_bytes = 0u64;

    while let Some(chunk) = payload.next().await {
        let bytes = match chunk {
            Ok(b) => b,
            Err(e) => {
                error!("Payload error: {}", e);
                let _ = fs::remove_file(&file_path).await;
                let mut metrics = config.metrics.lock().unwrap();
                metrics.errors += 1;
                return HttpResponse::InternalServerError().finish();
            }
        };

        hasher.update(&bytes);
        total_bytes += bytes.len() as u64;

        if let Err(e) = file.write_all(&bytes).await {
            error!("Failed to write to chunk file: {}", e);
            let _ = fs::remove_file(&file_path).await;
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            return HttpResponse::InternalServerError().finish();
        }
    }

    // Verify checksum
    let computed_checksum = format!("{:x}", hasher.finalize());
    if computed_checksum != checksum_str {
        error!(
            "Checksum mismatch: expected {}, got {}",
            checksum_str, computed_checksum
        );
        let _ = fs::remove_file(&file_path).await;
        let mut metrics = config.metrics.lock().unwrap();
        metrics.errors += 1;
        return HttpResponse::BadRequest().body("Checksum verification failed");
    }

    // Update metrics
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_bytes_stored += total_bytes;
    }

    info!("Stored chunk: {} ({} bytes)", checksum_str, total_bytes);
    HttpResponse::Ok().finish()
}

async fn get_chunk(
    checksum: web::Path<String>,
    config: web::Data<AppConfig>,
    req: actix_web::HttpRequest,
) -> impl Responder {
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_requests += 1;
        metrics.get_requests += 1;
    }

    let file_path = config.storage_dir.join(checksum.into_inner());

    // Check if file exists
    if !file_path.exists() {
        return HttpResponse::NotFound().finish();
    }

    // Get file metadata
    let metadata = match tokio::fs::metadata(&file_path).await {
        Ok(m) => m,
        Err(_) => return HttpResponse::NotFound().finish(),
    };

    let file_size = metadata.len();

    // Parse Range header if present
    let range_header = req.headers().get(actix_web::http::header::RANGE);

    if let Some(range_value) = range_header {
        if let Ok(range_str) = range_value.to_str() {
            // Parse "bytes=start-end" format
            if let Some(range) = parse_range(range_str, file_size) {
                let (start, end) = range;
                let content_length = end - start + 1;

                // Read the range
                let mut file = match TokioFile::open(&file_path).await {
                    Ok(f) => f,
                    Err(e) => {
                        error!("Failed to open file: {}", e);
                        let mut metrics = config.metrics.lock().unwrap();
                        metrics.errors += 1;
                        return HttpResponse::InternalServerError().finish();
                    }
                };

                if let Err(e) = file.seek(std::io::SeekFrom::Start(start)).await {
                    error!("Failed to seek: {}", e);
                    let mut metrics = config.metrics.lock().unwrap();
                    metrics.errors += 1;
                    return HttpResponse::InternalServerError().finish();
                }

                let mut buffer = vec![0u8; content_length as usize];
                if let Err(e) = file.read_exact(&mut buffer).await {
                    error!("Failed to read range: {}", e);
                    let mut metrics = config.metrics.lock().unwrap();
                    metrics.errors += 1;
                    return HttpResponse::InternalServerError().finish();
                }

                // Update metrics
                {
                    let mut metrics = config.metrics.lock().unwrap();
                    metrics.total_bytes_served += content_length;
                }

                return HttpResponse::PartialContent()
                    .insert_header((
                        actix_web::http::header::CONTENT_RANGE,
                        format!("bytes {}-{}/{}", start, end, file_size),
                    ))
                    .insert_header((
                        actix_web::http::header::CONTENT_LENGTH,
                        content_length.to_string(),
                    ))
                    .insert_header((
                        actix_web::http::header::ACCEPT_RANGES,
                        "bytes",
                    ))
                    .body(buffer);
            }
        }
    }

    // No range request, serve full file
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_bytes_served += file_size;
    }

    match actix_files::NamedFile::open(file_path) {
        Ok(mut nf) => {
            nf = nf.use_etag(true).use_last_modified(true);
            nf.into_response(&req)
        }
        Err(_) => {
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            HttpResponse::NotFound().finish()
        }
    }
}

async fn delete_chunk(checksum: web::Path<String>, config: web::Data<AppConfig>) -> impl Responder {
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_requests += 1;
        metrics.delete_requests += 1;
    }

    let file_path = config.storage_dir.join(checksum.into_inner());
    match fs::remove_file(file_path).await {
        Ok(_) => HttpResponse::Ok().finish(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HttpResponse::NotFound().finish(),
        Err(e) => {
            error!("Failed to delete chunk: {}", e);
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            HttpResponse::InternalServerError().finish()
        }
    }
}

fn get_disk_stats(_path: &Path) -> Result<(u64, u64, u64, f64), String> {
    let disk_info = sys_info::disk_info().map_err(|e| e.to_string())?;

    let total = disk_info.total * 1024; // Convert from KB to bytes
    let free = disk_info.free * 1024;
    let used = total - free;
    let usage_percent = (used as f64 / total as f64) * 100.0;

    Ok((total, free, used, usage_percent))
}

async fn count_files(dir: &Path) -> Result<u64, std::io::Error> {
    let mut count = 0u64;
    let mut entries = fs::read_dir(dir).await?;

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_file() {
            count += 1;
        }
    }

    Ok(count)
}

fn parse_range(range_str: &str, file_size: u64) -> Option<(u64, u64)> {
    // Parse "bytes=start-end" or "bytes=start-" or "bytes=-end"
    if !range_str.starts_with("bytes=") {
        return None;
    }

    let range_part = &range_str[6..];
    let parts: Vec<&str> = range_part.split('-').collect();

    if parts.len() != 2 {
        return None;
    }

    let start = if parts[0].is_empty() {
        // Suffix range: bytes=-500 (last 500 bytes)
        if let Ok(suffix_len) = parts[1].parse::<u64>() {
            file_size.saturating_sub(suffix_len)
        } else {
            return None;
        }
    } else {
        parts[0].parse::<u64>().ok()?
    };

    let end = if parts[1].is_empty() {
        file_size - 1
    } else {
        parts[1].parse::<u64>().ok()?.min(file_size - 1)
    };

    if start > end || start >= file_size {
        return None;
    }

    Some((start, end))
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv().ok();
    let subscriber = fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .finish();
    if let Err(e) = tracing::subscriber::set_global_default(subscriber) {
        eprintln!("Failed to initialise tracing subscriber: {e}");
    }

    let storage_dir = env::var("STORAGE_DIR").expect("STORAGE_DIR must be set");
    let config = web::Data::new(AppConfig {
        storage_dir: PathBuf::from(storage_dir),
        metrics: Arc::new(Mutex::new(Metrics::default())),
        start_time: Utc::now(),
    });

    fs::create_dir_all(&config.storage_dir).await?;

    let port = env::var("PORT").unwrap_or_else(|_| "8082".to_string());
    info!("Starting storage node on port {}", port);
    info!("Storage directory: {}", config.storage_dir.display());

    HttpServer::new(move || {
        App::new()
            .app_data(config.clone())
            .route("/health", web::get().to(health))
            .route("/metrics", web::get().to(metrics))
            .route("/chunks/{checksum}", web::put().to(put_chunk))
            .route("/chunks/{checksum}", web::get().to(get_chunk))
            .route("/chunks/{checksum}", web::delete().to(delete_chunk))
    })
    .bind(format!("0.0.0.0:{}", port))?
    .run()
    .await
}
