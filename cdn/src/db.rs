use diesel::pg::PgConnection;
use diesel::r2d2::{ConnectionManager, Pool};
use dotenv::dotenv;
use std::env;
use std::time::Duration;

pub type PgPool = Pool<ConnectionManager<PgConnection>>;

pub fn establish_connection() -> PgPool {
    dotenv().ok();

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let manager = ConnectionManager::<PgConnection>::new(database_url);

    // Parse pool configuration from env vars with sensible defaults
    let max_size = env::var("DB_POOL_MAX_SIZE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(50);

    let min_idle = env::var("DB_POOL_MIN_IDLE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);

    let connection_timeout_secs = env::var("DB_POOL_CONNECTION_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);

    let idle_timeout_secs = env::var("DB_POOL_IDLE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300); // 5 minutes

    tracing::info!(
        "Initializing database connection pool: max_size={}, min_idle={}, connection_timeout={}s, idle_timeout={}s",
        max_size, min_idle, connection_timeout_secs, idle_timeout_secs
    );

    Pool::builder()
        .max_size(max_size)
        .min_idle(Some(min_idle))
        .connection_timeout(Duration::from_secs(connection_timeout_secs))
        .idle_timeout(Some(Duration::from_secs(idle_timeout_secs)))
        .test_on_check_out(true)
        .build(manager)
        .expect("Could not build connection pool")
}
