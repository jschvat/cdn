use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::runtime::Runtime;
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, EnvFilter};
use trust_dns_server::server::ServerFuture;

mod config;
mod handler;
mod registry_sync;

use config::GeoDnsConfig;
use handler::GeoDnsHandler;
use registry_sync::RegistrySync;

fn main() {
    // Load configuration
    let config = match GeoDnsConfig::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Configuration error: {}", e);
            eprintln!("GeoDNS will not start. Set GEODNS_ENABLED=true to enable.");
            std::process::exit(0); // Exit gracefully, not an error
        }
    };

    // Check if GeoDNS is enabled
    if !config.enabled {
        println!("GeoDNS is disabled (GEODNS_ENABLED=false)");
        println!("This is normal for development environments.");
        println!("To enable, set GEODNS_ENABLED=true in your .env file");
        std::process::exit(0);
    }

    // Initialize logging
    let log_level = &config.log_level;
    let subscriber = fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new(log_level)),
        )
        .with_target(false)
        .finish();

    if let Err(e) = tracing::subscriber::set_global_default(subscriber) {
        eprintln!("Failed to initialize logging: {}", e);
    }

    // Validate configuration
    if let Err(e) = config.validate() {
        error!("Configuration validation failed: {}", e);
        std::process::exit(1);
    }

    info!("GeoDNS Server Starting");
    info!("  Domain: {}", config.domain);
    info!("  Bind: {}:{}", config.bind_address, config.port);
    info!("  Default IP: {}", config.default_ip);
    info!("  Regions configured: {}", config.regions.len());

    for region in &config.regions {
        info!(
            "    {} -> {} (countries: {}, priority: {})",
            region.name,
            region.ip,
            region.countries.join(", "),
            region.priority
        );
    }

    if config.regions.is_empty() {
        warn!("No regions configured! GeoDNS will always return default IP.");
        warn!("Configure regions with GEODNS_REGIONS environment variable.");
    }

    let rt = Runtime::new().expect("Failed to create Tokio runtime");

    rt.block_on(async {
        // Load MaxMind GeoIP database
        let db_path = format!("{}/GeoLite2-City.mmdb", env!("OUT_DIR"));
        info!("Loading GeoIP database from: {}", db_path);

        let reader = match maxminddb::Reader::open_readfile(&db_path) {
            Ok(r) => {
                info!("GeoIP database loaded successfully");
                r
            }
            Err(e) => {
                error!("Failed to load GeoIP database: {}", e);
                error!("Make sure the database was downloaded during build (check build.rs)");
                std::process::exit(1);
            }
        };

        // Initialize registry sync if enabled
        let registry_sync = if config.registry_sync_enabled {
            if let Some(ref url) = config.registry_url {
                info!("Initializing registry sync...");
                info!("  Registry URL: {}", url);
                info!("  Sync interval: {}s", config.registry_sync_interval);

                let sync = Arc::new(RegistrySync::new(
                    url.clone(),
                    config.regions.clone(),
                ));

                // Start background sync task
                sync.clone().start_sync_task(config.registry_sync_interval);

                Some(sync)
            } else {
                warn!("Registry sync enabled but no GEODNS_REGISTRY_URL configured");
                warn!("Falling back to static configuration only");
                None
            }
        } else {
            info!("Registry sync disabled - using static configuration only");
            None
        };

        // Create DNS handler
        let handler = GeoDnsHandler {
            reader: Arc::new(reader),
            config: Arc::new(config.clone()),
            registry_sync,
        };

        // Create DNS server
        let mut server = ServerFuture::new(handler);

        // Bind to socket
        let socket_addr: SocketAddr = format!("{}:{}", config.bind_address, config.port)
            .parse()
            .expect("Invalid bind address");

        let udp_socket = match UdpSocket::bind(socket_addr).await {
            Ok(s) => s,
            Err(e) => {
                error!("Failed to bind to {}:{}: {}", config.bind_address, config.port, e);
                if config.port == 53 {
                    error!("Port 53 requires root/admin privileges or CAP_NET_BIND_SERVICE capability");
                    error!("For development, use port 5354: GEODNS_PORT=5354");
                }
                std::process::exit(1);
            }
        };

        info!("✓ GeoDNS server listening on {}:{}", config.bind_address, config.port);
        info!("Ready to serve DNS queries for {}", config.domain);

        if config.port != 53 {
            warn!("Running on non-standard port {}. You'll need to query this port explicitly:", config.port);
            warn!("  dig @{} -p {} {}", config.bind_address, config.port, config.domain.trim_end_matches('.'));
        }

        server.register_socket(udp_socket);

        // Start server
        if let Err(e) = server.block_until_done().await {
            error!("GeoDNS server failed: {}", e);
            std::process::exit(1);
        }
    });
}
