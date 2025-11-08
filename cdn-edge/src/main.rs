
use actix_files::NamedFile;
use actix_web::{
    web, App, HttpRequest, HttpResponse, HttpServer, Responder,
    error::ErrorInternalServerError,
};
use dotenv::dotenv;
use futures_util::stream::StreamExt;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs::{self, File as TokioFile};
use tokio::io::AsyncWriteExt;
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, EnvFilter};

#[derive(Clone)]
struct AppConfig {
    origin_url: String,
    cache_dir: PathBuf,
    admin_token: String,
    cache_max_size_bytes: u64,
    cache_cleanup_interval: std::time::Duration,
}

impl AppConfig {
    fn from_env() -> Self {
        dotenv().ok();
        let origin_url = env::var("ORIGIN_URL").expect("ORIGIN_URL must be set");
        let cache_dir = env::var("CACHE_DIR").unwrap_or_else(|_| "./edge-cache".to_string());
        let admin_token = env::var("ADMIN_TOKEN").expect("ADMIN_TOKEN must be set");
        let cache_max_size_mb = env::var("CACHE_MAX_SIZE_MB").unwrap_or_else(|_| "1024".to_string()).parse::<u64>().unwrap_or(1024);
        let cache_cleanup_interval_s = env::var("CACHE_CLEANUP_INTERVAL_S").unwrap_or_else(|_| "60".to_string()).parse::<u64>().unwrap_or(60);

        Self {
            origin_url,
            cache_dir: PathBuf::from(cache_dir),
            admin_token,
            cache_max_size_bytes: cache_max_size_mb * 1024 * 1024,
            cache_cleanup_interval: std::time::Duration::from_secs(cache_cleanup_interval_s),
        }
    }
}

async fn get_file(
    req: HttpRequest,
    config: web::Data<Arc<AppConfig>>,
) -> impl Responder {
    let path = req.match_info().query("tail");
    let cache_path = config.cache_dir.join(path);

    if cache_path.exists() {
        info!("Cache HIT for: {}", path);
        // Update the file's modification time to mark it as recently used
        // Update file access time
        let _ = tokio::fs::File::open(&cache_path).await;

        return NamedFile::open(cache_path)
            .map(|nf| nf.into_response(&req))
            .unwrap_or_else(|_| HttpResponse::InternalServerError().finish());
    }

    info!("Cache MISS for: {}", path);
    let origin_fetch_url = format!("{}/media/{}", config.origin_url, path);

    let client = reqwest::Client::new();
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

    if let Some(parent) = cache_path.parent() {
        if let Err(e) = fs::create_dir_all(parent).await {
            error!("Failed to create cache directory: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    }

    let mut file = match TokioFile::create(&cache_path).await {
        Ok(f) => f,
        Err(e) => {
            error!("Failed to create cache file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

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
    let body_stream = tokio_stream::wrappers::ReceiverStream::new(rx).map_err(|e| {
        actix_web::error::ErrorInternalServerError(e)
    });

    HttpResponse::Ok().streaming(body_stream)
}

async fn invalidate_cache(
    req: HttpRequest,
    config: web::Data<Arc<AppConfig>>,
    path: web::Json<String>,
) -> impl Responder {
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

fn get_dir_size(path: &Path) -> std::pin::Pin<Box<dyn std::future::Future<Output = u64> + Send + '_>> {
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

async fn run_cache_cleanup_worker(config: Arc<AppConfig>) {
    info!("Cache cleanup worker started.");
    loop {
        tokio::time::sleep(config.cache_cleanup_interval).await;
        let cache_size = get_dir_size(&config.cache_dir).await;

        if cache_size > config.cache_max_size_bytes {
            info!("Cache size ({}) exceeds max ({}), cleaning up...", cache_size, config.cache_max_size_bytes);

            let mut dir = match fs::read_dir(&config.cache_dir).await {
                Ok(d) => d,
                Err(_) => continue,
            };

            let mut entries = Vec::new();
            while let Some(entry) = dir.next_entry().await.ok().flatten() {
                entries.push(entry);
            }

            // Sort by modification time (oldest first) - but metadata() is async
            // We'll need to collect metadata first
            let mut entries_with_time: Vec<(tokio::fs::DirEntry, Option<u64>)> = Vec::new();
            for entry in entries {
                let time = entry.metadata().await.ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
                entries_with_time.push((entry, time));
            }

            entries_with_time.sort_by_key(|(_, time)| *time);

            let mut freed_space = 0;
            for (entry, _) in entries_with_time {
                if cache_size - freed_space <= config.cache_max_size_bytes {
                    break;
                }
                if let Ok(metadata) = entry.metadata().await {
                    let file_size = metadata.len();
                    if fs::remove_file(entry.path()).await.is_ok() {
                        freed_space += file_size;
                    }
                }
            }
            info!("Cache cleanup finished, freed {} bytes", freed_space);
        }
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let subscriber = fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .finish();
    if let Err(e) = tracing::subscriber::set_global_default(subscriber) {
        eprintln!("Failed to initialise tracing subscriber: {e}");
    }

    let config = Arc::new(AppConfig::from_env());
    fs::create_dir_all(&config.cache_dir).await?;

    let worker_config = config.clone();
    tokio::spawn(run_cache_cleanup_worker(worker_config));

    info!("Starting edge server...");
    info!("Origin URL: {}", config.origin_url);
    info!("Cache directory: {:?}", config.cache_dir);

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(config.clone()))
            .route("/media/{tail:.*}", web::get().to(get_file))
            .route("/cache-invalidate", web::post().to(invalidate_cache))
    })
    .bind("0.0.0.0:8081")?
    .run()
    .await
}
