use actix_web::{web, HttpResponse, Responder};
use sha2::{Digest, Sha256};
use tokio::fs::{self, File as TokioFile};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tracing::{error, info};
use crate::disk::get_disk_stats;
use crate::range::parse_range;
use crate::AppConfig;

pub async fn put_chunk(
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

pub async fn get_chunk(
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

pub async fn delete_chunk(checksum: web::Path<String>, config: web::Data<AppConfig>) -> impl Responder {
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

/// Store a processed image variant
/// Variants are stored in a separate 'variants' subdirectory
pub async fn put_variant(
    variant_key: web::Path<String>,
    body: web::Bytes,
    config: web::Data<AppConfig>,
) -> impl Responder {
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_requests += 1;
        metrics.put_requests += 1;
    }

    let variant_key_str = variant_key.into_inner();

    // Sanitize variant key
    if variant_key_str.contains("..") || variant_key_str.starts_with('/') {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.errors += 1;
        return HttpResponse::BadRequest().body("Invalid variant key");
    }

    // Store variants in a separate subdirectory
    let variants_dir = config.storage_dir.join("variants");
    let file_path = variants_dir.join(&variant_key_str);

    info!("Storing variant: {}", variant_key_str);

    // Check if variant already exists
    if file_path.exists() {
        info!("Variant already exists: {}", variant_key_str);
        return HttpResponse::Ok().finish();
    }

    // Check disk space
    if let Ok((_, available, _, usage)) = get_disk_stats(&config.storage_dir) {
        if usage > 95.0 || available < 100 * 1024 * 1024 {
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            return HttpResponse::InsufficientStorage().body("Storage node is full");
        }
    }

    // Create parent directories
    if let Some(parent) = file_path.parent() {
        if let Err(e) = fs::create_dir_all(parent).await {
            error!("Failed to create variant directory: {}", e);
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            return HttpResponse::InternalServerError().finish();
        }
    }

    // Write variant to disk
    match fs::write(&file_path, &body).await {
        Ok(_) => {
            let mut metrics = config.metrics.lock().unwrap();
            metrics.total_bytes_stored += body.len() as u64;
            info!("Stored variant: {} ({} bytes)", variant_key_str, body.len());
            HttpResponse::Ok().finish()
        }
        Err(e) => {
            error!("Failed to write variant: {}", e);
            let mut metrics = config.metrics.lock().unwrap();
            metrics.errors += 1;
            HttpResponse::InternalServerError().finish()
        }
    }
}

/// Retrieve a processed image variant
pub async fn get_variant(
    variant_key: web::Path<String>,
    config: web::Data<AppConfig>,
    req: actix_web::HttpRequest,
) -> impl Responder {
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_requests += 1;
        metrics.get_requests += 1;
    }

    let variant_key_str = variant_key.into_inner();

    // Sanitize variant key
    if variant_key_str.contains("..") || variant_key_str.starts_with('/') {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.errors += 1;
        return HttpResponse::BadRequest().body("Invalid variant key");
    }

    let variants_dir = config.storage_dir.join("variants");
    let file_path = variants_dir.join(&variant_key_str);

    // Check if variant exists
    if !file_path.exists() {
        return HttpResponse::NotFound().finish();
    }

    // Get file metadata
    let metadata = match tokio::fs::metadata(&file_path).await {
        Ok(m) => m,
        Err(_) => return HttpResponse::NotFound().finish(),
    };

    let file_size = metadata.len();

    // Update metrics
    {
        let mut metrics = config.metrics.lock().unwrap();
        metrics.total_bytes_served += file_size;
    }

    // Serve the variant file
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
