use actix_web::{
    web, App, HttpResponse, HttpServer, Responder,
    error::ErrorInternalServerError,
};
use dotenv::dotenv;
use std::env;
use std::path::{Path, PathBuf};
use tokio::fs::{self, File as TokioFile};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::{error, info};
use tracing_subscriber::{fmt, EnvFilter};

#[derive(Clone)]
struct AppConfig {
    storage_dir: PathBuf,
}

async fn put_chunk(
    checksum: web::Path<String>,
    mut payload: web::Payload,
    config: web::Data<AppConfig>,
) -> impl Responder {
    use futures_util::StreamExt;

    let checksum_str = checksum.into_inner();
    let file_path = config.storage_dir.join(&checksum_str);

    if let Some(parent) = file_path.parent() {
        if !parent.exists() {
            if let Err(e) = fs::create_dir_all(parent).await {
                error!("Failed to create storage directory: {}", e);
                return HttpResponse::InternalServerError().finish();
            }
        }
    }

    let mut file = match TokioFile::create(&file_path).await {
        Ok(f) => f,
        Err(e) => {
            error!("Failed to create chunk file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    while let Some(chunk) = payload.next().await {
        let bytes = match chunk {
            Ok(b) => b,
            Err(e) => {
                error!("Payload error: {}", e);
                let _ = fs::remove_file(&file_path).await;
                return HttpResponse::InternalServerError().finish();
            }
        };

        if let Err(e) = file.write_all(&bytes).await {
            error!("Failed to write to chunk file: {}", e);
            let _ = fs::remove_file(&file_path).await;
            return HttpResponse::InternalServerError().finish();
        }
    }

    info!("Stored chunk: {}", checksum_str);
    HttpResponse::Ok().finish()
}

async fn get_chunk(
    checksum: web::Path<String>,
    config: web::Data<AppConfig>,
    req: actix_web::HttpRequest,
) -> impl Responder {
    let file_path = config.storage_dir.join(checksum.into_inner());
    match actix_files::NamedFile::open(file_path) {
        Ok(nf) => nf.into_response(&req),
        Err(_) => HttpResponse::NotFound().finish(),
    }
}

async fn delete_chunk(checksum: web::Path<String>, config: web::Data<AppConfig>) -> impl Responder {
    let file_path = config.storage_dir.join(checksum.into_inner());
    match fs::remove_file(file_path).await {
        Ok(_) => HttpResponse::Ok().finish(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HttpResponse::NotFound().finish(),
        Err(e) => {
            error!("Failed to delete chunk: {}", e);
            HttpResponse::InternalServerError().finish()
        }
    }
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
    });

    fs::create_dir_all(&config.storage_dir).await?;

    let port = env::var("PORT").unwrap_or_else(|_| "8082".to_string());
    info!("Starting storage node on port {}", port);

    HttpServer::new(move || {
        App::new()
            .app_data(config.clone())
            .route("/chunks/{checksum}", web::put().to(put_chunk))
            .route("/chunks/{checksum}", web::get().to(get_chunk))
            .route("/chunks/{checksum}", web::delete().to(delete_chunk))
    })
    .bind(format!("0.0.0.0:{}", port))?
    .run()
    .await
}
