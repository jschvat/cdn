use crate::config::AppConfig;
use crate::metrics::EdgeMetrics;
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info};

pub struct HealthMonitor {
    config: Arc<AppConfig>,
    metrics: Arc<EdgeMetrics>,
}

impl HealthMonitor {
    pub fn new(config: Arc<AppConfig>, metrics: Arc<EdgeMetrics>) -> Self {
        Self { config, metrics }
    }

    pub async fn run(&self) {
        info!("Health monitor started, reporting to origin every {} seconds", self.config.health_check_interval_s);

        loop {
            tokio::time::sleep(Duration::from_secs(self.config.health_check_interval_s)).await;

            if let Err(e) = self.report_health().await {
                error!("Failed to report health to origin: {}", e);
            }
        }
    }

    async fn report_health(&self) -> Result<(), String> {
        let stats = self.metrics.get_stats();

        let health_data = serde_json::json!({
            "edge_id": self.config.edge_id,
            "geo_location": self.config.geo_location,
            "cache_hits": stats.cache_hits,
            "cache_misses": stats.cache_misses,
            "cache_hit_rate": stats.cache_hit_rate(),
            "uptime_seconds": stats.uptime_seconds(),
            "status": "healthy",
        });

        let url = format!("{}/admin/edge-health", self.config.origin_url);
        let client = self.config.get_http_client();

        let response = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.config.admin_token))
            .json(&health_data)
            .send()
            .await
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("Origin returned status: {}", response.status()));
        }

        Ok(())
    }
}
