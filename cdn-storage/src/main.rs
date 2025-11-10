mod disk;
mod handlers;
mod metrics;
mod range;

use actix_web::{web, App, HttpServer};
use chrono::{DateTime, Utc};
use dotenv::dotenv;
use std::env;
use std::path::PathBuf;
use tokio::fs;
use tracing::info;
use tracing_subscriber::{fmt, EnvFilter};

use crate::metrics::SharedMetrics;

#[derive(Clone)]
pub struct AppConfig {
    pub storage_dir: PathBuf,
    pub metrics: SharedMetrics,
    pub start_time: DateTime<Utc>,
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
        metrics: metrics::new_shared_metrics(),
        start_time: Utc::now(),
    });

    fs::create_dir_all(&config.storage_dir).await?;

    let port = env::var("PORT").unwrap_or_else(|_| "8082".to_string());
    info!("Starting storage node on port {}", port);
    info!("Storage directory: {}", config.storage_dir.display());

    HttpServer::new(move || {
        App::new()
            .app_data(config.clone())
            .route("/health", web::get().to(handlers::health))
            .route("/metrics", web::get().to(handlers::metrics))
            .route("/chunks/{checksum}", web::put().to(handlers::put_chunk))
            .route("/chunks/{checksum}", web::get().to(handlers::get_chunk))
            .route("/chunks/{checksum}", web::delete().to(handlers::delete_chunk))
    })
    .bind(format!("0.0.0.0:{}", port))?
    .run()
    .await
}
