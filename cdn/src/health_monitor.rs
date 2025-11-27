use crate::logging::LogCategory;
use crate::models::StorageNode;
use crate::schema::storage_nodes;
use chrono::Utc;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use serde::Deserialize;
use std::time::Duration;

const HEALTH_CHECK_INTERVAL_SECS: u64 = 30;
const HEALTH_CHECK_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Deserialize)]
struct HealthResponse {
    status: String,
    disk_total_bytes: Option<u64>,
    disk_available_bytes: Option<u64>,
    disk_used_bytes: Option<u64>,
    disk_usage_percent: Option<f64>,
}

pub struct HealthMonitor {
    pool: Pool<ConnectionManager<PgConnection>>,
    client: reqwest::Client,
}

impl HealthMonitor {
    pub fn new(pool: Pool<ConnectionManager<PgConnection>>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(HEALTH_CHECK_TIMEOUT_SECS))
            .build()
            .expect("Failed to create HTTP client");

        Self { pool, client }
    }

    pub fn start(self) {
        tokio::spawn(async move {
            crate::cdn_log_info!(LogCategory::Storage, "Storage node health monitor started");
            self.run().await;
        });
    }

    async fn run(self) {
        let mut interval = tokio::time::interval(Duration::from_secs(HEALTH_CHECK_INTERVAL_SECS));

        loop {
            interval.tick().await;

            if let Err(e) = self.check_all_nodes().await {
                crate::cdn_log_error!(LogCategory::Storage, "Failed to check storage nodes: {}", e);
            }
        }
    }

    async fn check_all_nodes(&self) -> Result<(), String> {
        // Fetch all storage nodes from database
        let nodes = {
            let pool = self.pool.clone();
            tokio::task::spawn_blocking(move || {
                let mut conn = pool.get()
                    .map_err(|e| format!("Failed to get DB connection: {}", e))?;

                storage_nodes::table
                    .load::<StorageNode>(&mut conn)
                    .map_err(|e| format!("Failed to load storage nodes: {}", e))
            })
            .await
            .map_err(|e| format!("Task panicked: {}", e))??
        };

        if nodes.is_empty() {
            crate::cdn_log_warn!(LogCategory::Storage, "No storage nodes configured");
            return Ok(());
        }

        crate::cdn_log_debug!(LogCategory::Storage, "Checking health of {} storage node(s)", nodes.len());

        // Check each node
        for node in nodes {
            match self.check_node_health(&node).await {
                Ok(health) => {
                    let is_healthy = health.status == "healthy" || health.status == "degraded";

                    if is_healthy != node.is_healthy {
                        if is_healthy {
                            crate::cdn_log_info!(LogCategory::Storage, "Storage node {} is now HEALTHY", node.url);
                        } else {
                            crate::cdn_log_warn!(LogCategory::Storage, "Storage node {} is now UNHEALTHY", node.url);
                        }
                    }

                    if let Err(e) = self.update_node_health(
                        node.id,
                        is_healthy,
                        health.disk_total_bytes.map(|v| v as i64),
                        health.disk_available_bytes.map(|v| v as i64),
                        health.disk_usage_percent.map(|v| v as f32),
                    ).await {
                        crate::cdn_log_error!(LogCategory::Storage, "Failed to update health for node {}: {}", node.url, e);
                    }
                }
                Err(e) => {
                    crate::cdn_log_warn!(LogCategory::Storage, "Health check failed for node {}: {}", node.url, e);

                    // Mark as unhealthy if it was previously healthy
                    if node.is_healthy {
                        crate::cdn_log_warn!(LogCategory::Storage, "Marking storage node {} as UNHEALTHY", node.url);
                        if let Err(e) = self.update_node_health(node.id, false, None, None, None).await {
                            crate::cdn_log_error!(LogCategory::Storage, "Failed to mark node {} as unhealthy: {}", node.url, e);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    async fn check_node_health(&self, node: &StorageNode) -> Result<HealthResponse, String> {
        let health_url = format!("{}/health", node.url.trim_end_matches('/'));

        let response = self.client
            .get(&health_url)
            .send()
            .await
            .map_err(|e| format!("Request failed: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("HTTP {} from {}", response.status(), health_url));
        }

        let health: HealthResponse = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse health response: {}", e))?;

        Ok(health)
    }

    async fn update_node_health(
        &self,
        node_id: i32,
        is_healthy: bool,
        disk_total_bytes: Option<i64>,
        disk_available_bytes: Option<i64>,
        disk_usage_percent: Option<f32>,
    ) -> Result<(), String> {
        let pool = self.pool.clone();
        let now = Utc::now();

        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get()
                .map_err(|e| format!("Failed to get DB connection: {}", e))?;

            diesel::update(storage_nodes::table.find(node_id))
                .set((
                    storage_nodes::is_healthy.eq(is_healthy),
                    storage_nodes::last_health_check.eq(now),
                    storage_nodes::disk_total_bytes.eq(disk_total_bytes),
                    storage_nodes::disk_available_bytes.eq(disk_available_bytes),
                    storage_nodes::disk_usage_percent.eq(disk_usage_percent),
                    storage_nodes::updated_at.eq(now),
                ))
                .execute(&mut conn)
                .map_err(|e| format!("Failed to update node health: {}", e))?;

            Ok::<(), String>(())
        })
        .await
        .map_err(|e| format!("Task panicked: {}", e))??;

        Ok(())
    }
}
