use parking_lot::RwLock;
use serde::Serialize;
use std::time::Instant;

#[derive(Clone, Serialize)]
pub struct EdgeStats {
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub total_requests: u64,
    pub uptime_start: u64,
}

impl EdgeStats {
    pub fn cache_hit_rate(&self) -> f64 {
        if self.total_requests == 0 {
            return 0.0;
        }
        (self.cache_hits as f64 / self.total_requests as f64) * 100.0
    }

    pub fn uptime_seconds(&self) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        now - self.uptime_start
    }
}

pub struct EdgeMetrics {
    stats: RwLock<EdgeStats>,
}

impl EdgeMetrics {
    pub fn new() -> Self {
        let uptime_start = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Self {
            stats: RwLock::new(EdgeStats {
                cache_hits: 0,
                cache_misses: 0,
                total_requests: 0,
                uptime_start,
            }),
        }
    }

    pub fn record_cache_hit(&self) {
        let mut stats = self.stats.write();
        stats.cache_hits += 1;
        stats.total_requests += 1;
    }

    pub fn record_cache_miss(&self) {
        let mut stats = self.stats.write();
        stats.cache_misses += 1;
        stats.total_requests += 1;
    }

    pub fn get_stats(&self) -> EdgeStats {
        self.stats.read().clone()
    }
}
