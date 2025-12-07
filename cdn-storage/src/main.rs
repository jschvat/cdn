mod announcement;
mod disk;
mod handlers;
mod health_reporter;
mod metrics;
mod range;
mod signing;
mod tls;

use actix_web::{web, App, HttpServer};
use chrono::{DateTime, Utc};
use dotenv::dotenv;
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::fs;
use tracing::info;
use tracing_subscriber::{fmt, EnvFilter};

use cdn::{cdn_log_info, cdn_log_error, logging::LogCategory};
use crate::health_reporter::HealthReporter;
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
    let config = Arc::new(AppConfig {
        storage_dir: PathBuf::from(&storage_dir),
        metrics: metrics::new_shared_metrics(),
        start_time: Utc::now(),
    });

    fs::create_dir_all(&config.storage_dir).await?;

    let port = env::var("PORT").unwrap_or_else(|_| "8082".to_string());
    let use_tls = env::var("USE_TLS")
        .unwrap_or_else(|_| "false".to_string())
        .parse::<bool>()
        .unwrap_or(false);

    info!("Starting storage node on port {}", port);
    cdn_log_info!(LogCategory::Storage, "Storage node starting on port {} with storage dir: {}", port, storage_dir);
    cdn_log_info!(LogCategory::Storage, "TLS enabled: {}", use_tls);

    // Setup service announcement/discovery
    let registry_url = env::var("REGISTRY_URL").unwrap_or_else(|_| "http://localhost:8080".to_string());
    let hostname = env::var("HOSTNAME").unwrap_or_else(|_| {
        hostname::get()
            .ok()
            .and_then(|h| h.into_string().ok())
            .unwrap_or_else(|| "localhost".to_string())
    });
    let service_url = format!("http://{}:{}", hostname, port);

    // Get initial disk stats for registration metadata
    let (disk_total, disk_available, disk_used, disk_usage_percent) =
        match disk::get_disk_stats(&config.storage_dir) {
            Ok(stats) => stats,
            Err(e) => {
                cdn_log_error!(LogCategory::Storage, "Failed to get disk stats for registration: {}", e);
                (0, 0, 0, 0.0)
            }
        };

    let mut metadata = std::collections::HashMap::new();
    metadata.insert("storage_dir".to_string(), storage_dir.clone());
    metadata.insert("tls_enabled".to_string(), use_tls.to_string());
    metadata.insert("disk_total_bytes".to_string(), disk_total.to_string());
    metadata.insert("disk_available_bytes".to_string(), disk_available.to_string());
    metadata.insert("disk_used_bytes".to_string(), disk_used.to_string());
    metadata.insert("disk_usage_percent".to_string(), format!("{:.2}", disk_usage_percent));

    let announcer = announcement::ServiceAnnouncer::new(
        registry_url.clone(),
        announcement::ServiceType::Storage,
        service_url.clone(),
        hostname.clone(),
        port.parse().unwrap_or(8082),
        metadata,
    );

    // Start heartbeat loop
    announcer.start_heartbeat_loop();
    cdn_log_info!(LogCategory::Storage, "Service announcer started (registry: {}, service: {})", registry_url, service_url);

    // Start health reporter
    let health_reporter = HealthReporter::new(
        registry_url.clone(),
        service_url.clone(),
        Arc::clone(&config),
    );
    tokio::spawn(async move {
        health_reporter.run().await;
    });

    let config_data = web::Data::new((*config).clone());

    let server = HttpServer::new(move || {
        App::new()
            .wrap(signing::SignatureVerification)
            .app_data(config_data.clone())
            .route("/health", web::get().to(handlers::health))
            .route("/metrics", web::get().to(handlers::metrics))
            .route("/chunks/{checksum}", web::put().to(handlers::put_chunk))
            .route("/chunks/{checksum}", web::get().to(handlers::get_chunk))
            .route("/chunks/{checksum}", web::delete().to(handlers::delete_chunk))
            .route("/variants/{tail:.*}", web::put().to(handlers::put_variant))
            .route("/variants/{tail:.*}", web::get().to(handlers::get_variant))
    });

    cdn_log_info!(LogCategory::Storage, "Storage node ready and accepting requests");

    if use_tls {
        let tls_config = tls::load_tls_config()?;
        info!("Starting storage node with TLS on https://0.0.0.0:{}", port);
        cdn_log_info!(LogCategory::Storage, "Starting with TLS on https://0.0.0.0:{}", port);
        server
            .bind_rustls_021(format!("0.0.0.0:{}", port), tls_config)?
            .run()
            .await
    } else {
        info!("Starting storage node without TLS on http://0.0.0.0:{}", port);
        cdn_log_info!(LogCategory::Storage, "Starting without TLS on http://0.0.0.0:{}", port);
        server
            .bind(format!("0.0.0.0:{}", port))?
            .run()
            .await
    }
}
