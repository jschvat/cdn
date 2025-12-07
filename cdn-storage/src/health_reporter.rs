use crate::disk::get_disk_stats;
use crate::metrics::SharedMetrics;
use crate::AppConfig;
use cdn::{cdn_log_error, cdn_log_info, logging::LogCategory};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

pub struct HealthReporter {
    registry_url: String,
    service_url: String,
    config: Arc<AppConfig>,
}

impl HealthReporter {
    pub fn new(registry_url: String, service_url: String, config: Arc<AppConfig>) -> Self {
        Self {
            registry_url,
            service_url,
            config,
        }
    }

    pub async fn run(&self) {
        cdn_log_info!(LogCategory::Storage, "Health reporter started, reporting every 30 seconds to {}", self.registry_url);

        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;

            if let Err(e) = self.report_health().await {
                cdn_log_error!(LogCategory::Storage, "Failed to report health: {}", e);
            }
        }
    }

    async fn report_health(&self) -> Result<(), String> {
        // Get disk stats
        let (disk_total, disk_available, disk_used, disk_usage_percent) =
            get_disk_stats(&self.config.storage_dir)
                .map_err(|e| format!("Failed to get disk stats: {}", e))?;

        // Get metrics
        let metrics = self.config.metrics.lock().unwrap();
        let uptime = chrono::Utc::now()
            .signed_duration_since(self.config.start_time)
            .num_seconds();

        // Determine health status
        let status = if disk_usage_percent > 95.0 {
            "unhealthy"
        } else if disk_usage_percent > 85.0 {
            "degraded"
        } else {
            "healthy"
        };

        let health_data = json!({
            "service_url": self.service_url,
            "status": status,
            "disk_total_bytes": disk_total,
            "disk_available_bytes": disk_available,
            "disk_used_bytes": disk_used,
            "disk_usage_percent": disk_usage_percent,
            "total_requests": metrics.total_requests,
            "total_bytes_stored": metrics.total_bytes_stored,
            "total_bytes_served": metrics.total_bytes_served,
            "put_requests": metrics.put_requests,
            "get_requests": metrics.get_requests,
            "delete_requests": metrics.delete_requests,
            "errors": metrics.errors,
            "uptime_seconds": uptime,
        });

        drop(metrics);

        let url = format!("{}/admin/storage-health", self.registry_url);
        let client = reqwest::Client::new();

        let response = client
            .post(&url)
            .json(&health_data)
            .send()
            .await
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("Registry returned status: {}", response.status()));
        }

        cdn_log_info!(
            LogCategory::Storage,
            "Health reported: status={}, disk_usage={:.1}%, requests={}",
            status,
            disk_usage_percent,
            metrics.total_requests
        );

        Ok(())
    }
}
