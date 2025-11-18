use dotenv::dotenv;
use once_cell::sync::Lazy;
use std::env;
use std::path::PathBuf;
use std::time::Duration;

static HTTP_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    build_http_client().expect("Failed to build HTTP client")
});

fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    let accept_invalid_certs = env::var("ACCEPT_INVALID_TLS_CERTS")
        .unwrap_or_else(|_| "false".to_string())
        .parse::<bool>()
        .unwrap_or(false);

    if accept_invalid_certs {
        tracing::warn!(
            "⚠️  WARNING: Accepting invalid TLS certificates. This should ONLY be used in development!"
        );
    }

    reqwest::Client::builder()
        .danger_accept_invalid_certs(accept_invalid_certs)
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .build()
}

#[derive(Clone)]
pub struct AppConfig {
    pub origin_url: String,
    pub cache_dir: PathBuf,
    pub admin_token: String,
    pub cache_max_size_bytes: u64,
    pub cache_cleanup_interval: Duration,
    pub edge_id: String,
    pub geo_location: Option<String>,
    pub port: u16,
    pub enable_prefetch: bool,
    pub prefetch_interval_s: u64,
    pub health_check_interval_s: u64,
    // GeoDNS metadata
    pub region: Option<String>,
    pub countries: Option<String>,
    pub public_ip: Option<String>,
    pub priority: Option<u8>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        dotenv().ok();

        let origin_url = env::var("ORIGIN_URL").expect("ORIGIN_URL must be set");
        let cache_dir =
            env::var("CACHE_DIR").unwrap_or_else(|_| "./edge-cache".to_string());
        let admin_token = env::var("ADMIN_TOKEN").expect("ADMIN_TOKEN must be set");

        let cache_max_size_mb = env::var("CACHE_MAX_SIZE_MB")
            .unwrap_or_else(|_| "1024".to_string())
            .parse::<u64>()
            .unwrap_or(1024);

        let cache_cleanup_interval_s = env::var("CACHE_CLEANUP_INTERVAL_S")
            .unwrap_or_else(|_| "60".to_string())
            .parse::<u64>()
            .unwrap_or(60);

        let edge_id = env::var("EDGE_ID").unwrap_or_else(|_| "edge-default".to_string());

        let geo_location = env::var("GEO_LOCATION").ok().filter(|s| !s.is_empty());

        let port = env::var("PORT")
            .unwrap_or_else(|_| "8081".to_string())
            .parse::<u16>()
            .unwrap_or(8081);

        let enable_prefetch = env::var("ENABLE_PREFETCH")
            .unwrap_or_else(|_| "true".to_string())
            .parse::<bool>()
            .unwrap_or(true);

        let prefetch_interval_s = env::var("PREFETCH_INTERVAL_S")
            .unwrap_or_else(|_| "300".to_string())
            .parse::<u64>()
            .unwrap_or(300);

        let health_check_interval_s = env::var("HEALTH_CHECK_INTERVAL_S")
            .unwrap_or_else(|_| "30".to_string())
            .parse::<u64>()
            .unwrap_or(30);

        // GeoDNS metadata
        let region = env::var("GEODNS_REGION").ok().filter(|s| !s.is_empty());
        let countries = env::var("GEODNS_COUNTRIES").ok().filter(|s| !s.is_empty());
        let public_ip = env::var("GEODNS_PUBLIC_IP").ok().filter(|s| !s.is_empty());
        let priority = env::var("GEODNS_PRIORITY")
            .ok()
            .and_then(|p| p.parse::<u8>().ok());

        Self {
            origin_url,
            cache_dir: PathBuf::from(cache_dir),
            admin_token,
            cache_max_size_bytes: cache_max_size_mb * 1024 * 1024,
            cache_cleanup_interval: Duration::from_secs(cache_cleanup_interval_s),
            edge_id,
            geo_location,
            port,
            enable_prefetch,
            prefetch_interval_s,
            health_check_interval_s,
            region,
            countries,
            public_ip,
            priority,
        }
    }

    pub fn get_http_client(&self) -> &'static reqwest::Client {
        &HTTP_CLIENT
    }
}
