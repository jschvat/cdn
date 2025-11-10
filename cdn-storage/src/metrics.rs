use std::sync::{Arc, Mutex};
use serde::Serialize;

#[derive(Default, Clone)]
pub struct Metrics {
    pub total_requests: u64,
    pub total_bytes_stored: u64,
    pub total_bytes_served: u64,
    pub put_requests: u64,
    pub get_requests: u64,
    pub delete_requests: u64,
    pub errors: u64,
}

#[derive(Serialize)]
pub struct MetricsResponse {
    pub total_requests: u64,
    pub total_bytes_stored: u64,
    pub total_bytes_served: u64,
    pub put_requests: u64,
    pub get_requests: u64,
    pub delete_requests: u64,
    pub errors: u64,
    pub uptime_seconds: i64,
}

pub type SharedMetrics = Arc<Mutex<Metrics>>;

pub fn new_shared_metrics() -> SharedMetrics {
    Arc::new(Mutex::new(Metrics::default()))
}
