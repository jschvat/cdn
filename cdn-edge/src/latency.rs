use dashmap::DashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use tracing::{debug, info, warn};

/// Measures and caches latency to storage nodes
pub struct LatencyMonitor {
    /// Cache of latency measurements: URL -> (latency_ms, last_measured)
    latency_cache: Arc<DashMap<String, (u64, Instant)>>,
    /// How long to cache latency measurements
    cache_ttl: Duration,
    /// HTTP client for making requests
    client: reqwest::Client,
}

impl LatencyMonitor {
    pub fn new(cache_ttl_seconds: u64) -> Self {
        Self {
            latency_cache: Arc::new(DashMap::new()),
            cache_ttl: Duration::from_secs(cache_ttl_seconds),
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    /// Measure latency to a given URL by making a HEAD request
    pub async fn measure_latency(&self, url: &str) -> Result<u64, String> {
        let start = Instant::now();

        let health_url = format!("{}/health", url);

        match timeout(Duration::from_secs(2), self.client.head(&health_url).send()).await {
            Ok(Ok(response)) => {
                if response.status().is_success() {
                    let latency_ms = start.elapsed().as_millis() as u64;
                    debug!("Measured latency to {}: {}ms", url, latency_ms);
                    Ok(latency_ms)
                } else {
                    Err(format!("Health check failed: {}", response.status()))
                }
            }
            Ok(Err(e)) => Err(format!("Request failed: {}", e)),
            Err(_) => Err("Request timeout".to_string()),
        }
    }

    /// Get cached latency or measure if cache expired
    pub async fn get_latency(&self, url: &str) -> Option<u64> {
        // Check cache first
        if let Some(entry) = self.latency_cache.get(url) {
            let (latency, measured_at) = *entry;
            if measured_at.elapsed() < self.cache_ttl {
                debug!("Using cached latency for {}: {}ms", url, latency);
                return Some(latency);
            }
        }

        // Cache expired or missing - measure
        match self.measure_latency(url).await {
            Ok(latency) => {
                self.latency_cache.insert(url.to_string(), (latency, Instant::now()));
                Some(latency)
            }
            Err(e) => {
                warn!("Failed to measure latency to {}: {}", url, e);
                None
            }
        }
    }

    /// Select the storage node with lowest latency from a list
    pub async fn select_nearest_storage(&self, storage_urls: &[String]) -> Option<(String, u64)> {
        if storage_urls.is_empty() {
            return None;
        }

        let mut results = Vec::new();

        // Measure latency to all storage nodes concurrently
        for url in storage_urls {
            if let Some(latency) = self.get_latency(url).await {
                results.push((url.clone(), latency));
            }
        }

        if results.is_empty() {
            warn!("No storage nodes responded to latency checks");
            return None;
        }

        // Sort by latency (lowest first)
        results.sort_by_key(|(_, latency)| *latency);

        let (best_url, best_latency) = &results[0];
        info!(
            "Selected nearest storage: {} ({}ms) from {} candidates",
            best_url,
            best_latency,
            results.len()
        );

        Some((best_url.clone(), *best_latency))
    }

    /// Background worker to periodically refresh latency measurements
    pub async fn run_refresh_worker(self: Arc<Self>, storage_urls: Vec<String>, interval_seconds: u64) {
        info!("Starting latency refresh worker (interval: {}s)", interval_seconds);

        loop {
            tokio::time::sleep(Duration::from_secs(interval_seconds)).await;

            debug!("Refreshing latency measurements for {} storage nodes", storage_urls.len());

            for url in &storage_urls {
                if let Err(e) = self.measure_latency(url).await {
                    warn!("Latency measurement failed for {}: {}", url, e);
                } else {
                    if let Some(entry) = self.latency_cache.get(url) {
                        let (latency, _) = *entry;
                        debug!("Refreshed latency for {}: {}ms", url, latency);
                    }
                }
            }
        }
    }

    /// Get all current latency measurements
    pub fn get_all_latencies(&self) -> Vec<(String, u64, Duration)> {
        self.latency_cache
            .iter()
            .map(|entry| {
                let (url, (latency, measured_at)) = (entry.key().clone(), *entry.value());
                let age = measured_at.elapsed();
                (url, latency, age)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_latency_cache() {
        let monitor = LatencyMonitor::new(300); // 5 min TTL

        // Manually insert a measurement
        monitor.latency_cache.insert(
            "http://localhost:8080".to_string(),
            (50, Instant::now()),
        );

        // Should get cached value
        let latency = monitor.get_latency("http://localhost:8080").await;
        assert!(latency.is_some());
    }
}
