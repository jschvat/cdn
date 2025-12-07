mod analytics;
mod auth;
mod cache;
mod csrf;
mod db;
mod edge_manager;
mod handlers;
mod health_monitor;
mod http_client;
#[macro_use]
pub mod logging;
mod models;
mod request_signing;
mod schema;
mod service_registry;
mod types;
pub mod job_processor;
pub mod notification;

use actix_cors::Cors;
use actix_governor::{Governor, GovernorConfigBuilder};
use std::env;
use actix_web::http::header::CACHE_CONTROL;
use actix_web::middleware::{Compress, DefaultHeaders, Logger};
use actix_web::{web, App, HttpServer};
use actix_web_prom::PrometheusMetricsBuilder;
use dotenv::dotenv;
use std::time::Duration;
use tracing::subscriber::set_global_default;
use crate::job_processor::JobProcessor;
use crate::notification::NotificationService;
use std::sync::Arc;
use tracing_subscriber::{fmt, EnvFilter};
use crate::health_monitor::HealthMonitor;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv().ok();

    let subscriber = fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .finish();
    if let Err(e) = set_global_default(subscriber) {
        eprintln!("Failed to initialise tracing subscriber: {e}");
    }

    let pool = db::establish_connection();
    let app_config = types::AppConfig::from_env();
    if let Err(e) = app_config.ensure_base_dirs() {
        eprintln!("Failed to ensure upload directories exist: {e}");
    }

    let worker_count = std::cmp::max(2, num_cpus::get_physical());
    let per_second = std::cmp::max(1, app_config.rate_limit_per_second());
    let burst = std::cmp::max(per_second, app_config.rate_limit_burst());
    let governor_conf = GovernorConfigBuilder::default()
        .per_second(per_second as u64)
        .burst_size(burst)
        .finish()
        .expect("governor configuration");



    let auth_governor_conf = GovernorConfigBuilder::default()
        .per_second(2) // Only 2 auth attempts per second
        .burst_size(5) // Allow burst of 5
        .finish()
        .expect("auth governor configuration");

    // Lenient rate limiting for internal/edge traffic
    let internal_governor_conf = GovernorConfigBuilder::default()
        .per_second(1000)
        .burst_size(2000)
        .finish()
        .expect("internal governor configuration");


    let payload_cfg = web::PayloadConfig::new(app_config.max_upload_bytes());
    let prometheus = PrometheusMetricsBuilder::new("cdn")
        .endpoint("/metrics")
        .build()
        .expect("prometheus middleware");

    // Initialize high-performance cache layer
    let file_cache = web::Data::new(cache::FileCache::new(10_000, 300));
    tracing::info!("Initialized file metadata cache (capacity: 10,000, TTL: 300s)");

    let notification_service = web::Data::new(NotificationService::new());

    let job_processor = web::Data::new(JobProcessor::new(pool.clone(), Arc::new(app_config.clone())));

    // Initialize service registry for edge/storage discovery
    let service_registry = Arc::new(service_registry::ServiceRegistry::new());
    service_registry.clone().start_health_checker();
    tracing::info!("Service registry initialized with health checker");
    let service_registry_data = web::Data::new(service_registry);

    // Start storage node health monitoring
    let health_monitor = HealthMonitor::new(pool.clone());
    health_monitor.start();
    tracing::info!("Storage node health monitor started");

    // Initialize edge server manager
    let edge_manager = edge_manager::EdgeManager::new();
    edge_manager.init_from_config(app_config.edge_servers.clone());
    tracing::info!("Edge server manager initialized with {} edge servers", app_config.edge_servers.len());

    // Start edge server health checker
    let edge_health_checker = edge_manager.clone();
    tokio::spawn(async move {
        edge_manager::run_edge_health_checker(edge_health_checker).await;
    });

    let edge_manager = web::Data::new(edge_manager);

    HttpServer::new(move || {
        let app_pool = pool.clone();
        let config = app_config.clone();
        let cache = file_cache.clone();
        let cache_header_value = config.cache_control_value();
        let governor_conf = governor_conf.clone();
        let auth_governor_conf = auth_governor_conf.clone();
        let payload_cfg = payload_cfg.clone();
        let prometheus = prometheus.clone();
        let cors = Cors::default()
            .allowed_origin(config.cors_allowed_origin())
            .allowed_methods(vec!["GET", "POST", "PATCH", "DELETE", "OPTIONS"])
            .allow_any_header()
            .max_age(3600);

        App::new()
            .wrap(prometheus.clone())
            .wrap(Logger::default())
            .wrap(cors)
            .wrap(csrf::CsrfProtection)
            .wrap(Compress::default())
            .app_data(web::Data::new(app_pool))
            .app_data(web::Data::new(config.clone()))
            .app_data(cache.clone())
            .app_data(notification_service.clone())
            .app_data(job_processor.clone())
            .app_data(service_registry_data.clone())
            .app_data(edge_manager.clone())
            .app_data(payload_cfg.clone())
            .service(
                web::scope("/upload")
                    .wrap(Governor::new(&governor_conf))
                    .wrap(DefaultHeaders::new().add((CACHE_CONTROL, "no-store")))
                    .route("", web::post().to(handlers::upload_file)),
            )
            .service(
                web::resource("/files")
                    .route(web::get().to(handlers::list_files)),
            )
            .service(
                web::resource("/api/files")
                    .route(web::get().to(handlers::list_files)),
            )
            .service(
                web::resource("/files/{file_id}")
                    .route(web::get().to(handlers::download_file))
                    .route(web::patch().to(handlers::update_file))
                    .route(web::delete().to(handlers::delete_file)),
            )
            .service(
                web::resource("/api/files/{file_id}")
                    .route(web::get().to(handlers::download_file))
                    .route(web::patch().to(handlers::update_file))
                    .route(web::delete().to(handlers::delete_file)),
            )
            .service(
                web::resource("/files/{file_id}/variants")
                    .route(web::get().to(handlers::resolve_best_variant)),
            )
            .service(
                web::resource("/files/{file_id}/list-variants")
                    .route(web::get().to(handlers::list_variants)),
            )
            .service(
                web::resource("/files/{file_id}/short-links")
                    .route(web::post().to(handlers::create_short_link))
                    .route(web::get().to(handlers::list_short_links)),
            )
            .service(
                web::resource("/api/short-links/resolve/{slug}")
                    .route(web::get().to(handlers::resolve_short_link_for_edge)),
            )
            .service(
                web::scope("/auth")
                    .wrap(Governor::new(&auth_governor_conf))
                    .route("/register", web::post().to(handlers::register))
                    .route("/login", web::post().to(handlers::login))
                    .route("/refresh", web::post().to(handlers::refresh_token))
                    .route("/logout", web::post().to(handlers::logout))
                    .route("/me", web::get().to(handlers::me)),
            )
            .service(
                web::scope("/internal/v1")
                    .wrap(Governor::new(&internal_governor_conf))
                    .route("/files/{file_id}", web::get().to(handlers::internal_get_file))
            )
            .service(web::resource("/s/{slug}").route(web::get().to(handlers::resolve_short_link)))
            .service(web::resource("/health").route(web::get().to(handlers::health_check)))
            .service(web::resource("/stats").route(web::get().to(handlers::get_user_stats)))
            .service(web::resource("/api/stats").route(web::get().to(handlers::get_user_stats)))
            .service(web::resource("/admin/cache-stats").route(web::get().to(handlers::cache_stats)))
            .service(web::resource("/admin/cleanup").route(web::post().to(handlers::cleanup)))
            .service(web::resource("/admin/reprocess-image/{file_id}").route(web::post().to(handlers::reprocess_image)))
            .service(web::resource("/admin/edge-status").route(web::get().to(handlers::get_edge_status)))
            .service(web::resource("/admin/storage-nodes").route(web::get().to(handlers::get_storage_nodes)))
            .service(web::resource("/admin/file-distribution").route(web::get().to(handlers::get_file_distribution)))
            .service(web::resource("/admin/storage-node-files/{storage_url}").route(web::get().to(handlers::get_storage_node_files)))
            // Service registry/discovery endpoints
            .service(
                web::scope("/api/registry")
                    .route("/register", web::post().to(handlers::registry::register_service))
                    .route("/heartbeat", web::post().to(handlers::registry::heartbeat))
                    .route("/services", web::get().to(handlers::registry::get_all_services))
                    .route("/services/{service_type}", web::get().to(handlers::registry::get_services))
                    .route("/services/{service_type}/healthy", web::get().to(handlers::registry::get_healthy_services))
                    .route("/service/{service_id}", web::get().to(handlers::registry::get_service))
                    .route("/service/{service_id}", web::delete().to(handlers::registry::deregister_service))
            )
            // Edge server routes
            .service(web::resource("/admin/edge-health").route(web::post().to(handlers::edge_health_report)))
            .service(web::resource("/admin/storage-health").route(web::post().to(handlers::storage_health_report)))
            .service(web::resource("/admin/popular-files").route(web::get().to(handlers::get_popular_files)))
            .service(web::resource("/admin/push-file/{file_id}").route(web::post().to(handlers::push_file_to_edge)))
            .service(web::resource("/api/nearest-edge").route(web::get().to(handlers::get_nearest_edge)))
            // Log management routes
            .service(web::resource("/admin/logs").route(web::get().to(handlers::get_logs)))
            .service(web::resource("/admin/logs/category/{category}").route(web::get().to(handlers::get_logs_by_category)))
            .service(web::resource("/admin/logs/counts").route(web::get().to(handlers::get_log_counts)))
            .service(web::resource("/admin/logs/config").route(web::get().to(handlers::get_log_config)).route(web::put().to(handlers::update_log_config)))
            .service(web::resource("/admin/logs/clear").route(web::post().to(handlers::clear_logs)))
            .service(
                web::scope("/media")
                    .wrap(DefaultHeaders::new().add((CACHE_CONTROL, cache_header_value.clone())))
                    .route("/{filepath:.*}", web::get().to(handlers::files::serve_media)),
            )
    })
    .workers(worker_count)
    .keep_alive(Duration::from_secs(90))
    .backlog(1024)
    .client_request_timeout(Duration::from_secs(30))
    .client_disconnect_timeout(Duration::from_secs(5))
    .max_connection_rate(1024)
    .max_connections(20_000)
    .bind((
        env::var("BIND_ADDRESS").unwrap_or_else(|_| "127.0.0.1".to_string()),
        env::var("PORT")
            .unwrap_or_else(|_| "8080".to_string())
            .parse::<u16>()
            .unwrap_or(8080)
    ))?
    .run()
    .await
}
