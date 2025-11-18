use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::time;
use tracing::{error, info, warn};

use crate::config::GeoRegion;

/// Service information from the CDN registry
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServiceInfo {
    pub service_type: ServiceType,
    pub url: String,
    pub hostname: String,
    pub port: u16,
    pub status: ServiceStatus,
    pub last_heartbeat: String,
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceType {
    Storage,
    Edge,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub enum ServiceStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

#[derive(Debug, Deserialize)]
pub struct ServicesResponse {
    pub services: Vec<ServiceInfo>,
    pub count: usize,
}

/// Registry sync client that fetches and maintains dynamic region mappings
pub struct RegistrySync {
    registry_url: String,
    regions: Arc<RwLock<Vec<GeoRegion>>>,
    static_regions: Vec<GeoRegion>,
    client: reqwest::Client,
}

impl RegistrySync {
    pub fn new(registry_url: String, static_regions: Vec<GeoRegion>) -> Self {
        Self {
            registry_url,
            regions: Arc::new(RwLock::new(static_regions.clone())),
            static_regions,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("Failed to create HTTP client"),
        }
    }

    /// Get current dynamic regions
    pub fn get_regions(&self) -> Vec<GeoRegion> {
        self.regions.read().unwrap().clone()
    }

    /// Fetch healthy edge services from the registry
    async fn fetch_edge_services(&self) -> Result<Vec<ServiceInfo>, Box<dyn std::error::Error>> {
        let url = format!("{}/services/edge/healthy", self.registry_url);

        let response = self.client
            .get(&url)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(format!("Registry returned status: {}", response.status()).into());
        }

        let services: ServicesResponse = response.json().await?;
        Ok(services.services)
    }

    /// Convert service metadata to GeoRegion
    fn service_to_region(&self, service: &ServiceInfo) -> Option<GeoRegion> {
        // Extract region name from metadata
        let name = service.metadata.get("region")?.clone();

        // Extract IP from URL or hostname
        let ip = if let Some(ip_str) = service.metadata.get("ip") {
            ip_str.clone()
        } else {
            // Try to extract from URL
            service.url
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .split(':')
                .next()
                .unwrap_or(&service.hostname)
                .to_string()
        };

        // Extract countries from metadata (comma-separated)
        let countries = service.metadata
            .get("countries")?
            .split(',')
            .map(|s| s.trim().to_uppercase())
            .collect();

        // Extract priority (default to 10 if not specified)
        let priority = service.metadata
            .get("priority")
            .and_then(|p| p.parse().ok())
            .unwrap_or(10);

        Some(GeoRegion {
            name,
            ip,
            countries,
            cities: None,
            priority,
        })
    }

    /// Sync regions from registry
    pub async fn sync(&self) -> Result<(), Box<dyn std::error::Error>> {
        info!("Syncing service registry...");

        match self.fetch_edge_services().await {
            Ok(services) => {
                let mut dynamic_regions = Vec::new();

                for service in &services {
                    if let Some(region) = self.service_to_region(service) {
                        info!(
                            "  Discovered region: {} -> {} (countries: {}, priority: {})",
                            region.name,
                            region.ip,
                            region.countries.join(", "),
                            region.priority
                        );
                        dynamic_regions.push(region);
                    } else {
                        warn!(
                            "  Service {}:{} missing required metadata (region, countries)",
                            service.hostname, service.port
                        );
                    }
                }

                // Merge with static regions (dynamic takes precedence)
                let mut merged_regions = dynamic_regions;

                // Add static regions that don't conflict with dynamic ones
                for static_region in &self.static_regions {
                    if !merged_regions.iter().any(|r| r.name == static_region.name) {
                        merged_regions.push(static_region.clone());
                    }
                }

                // Sort by priority (descending)
                merged_regions.sort_by(|a, b| b.priority.cmp(&a.priority));

                // Update regions
                {
                    let mut regions = self.regions.write().unwrap();
                    *regions = merged_regions.clone();
                }

                info!(
                    "✓ Registry sync complete: {} total regions ({} from registry, {} static)",
                    merged_regions.len(),
                    services.len(),
                    self.static_regions.len()
                );

                Ok(())
            }
            Err(e) => {
                warn!("Failed to sync registry: {}. Using static configuration.", e);

                // Fall back to static regions on error
                {
                    let mut regions = self.regions.write().unwrap();
                    *regions = self.static_regions.clone();
                }

                Err(e)
            }
        }
    }

    /// Start background sync task
    pub fn start_sync_task(self: Arc<Self>, interval_secs: u64) {
        let registry_url = self.registry_url.clone();

        tokio::spawn(async move {
            let mut interval = time::interval(Duration::from_secs(interval_secs));

            // Initial sync
            if let Err(e) = self.sync().await {
                error!("Initial registry sync failed: {}", e);
            }

            loop {
                interval.tick().await;

                if let Err(e) = self.sync().await {
                    error!("Registry sync failed: {}", e);
                }
            }
        });

        info!(
            "Registry sync task started (interval: {}s, URL: {})",
            interval_secs, registry_url
        );
    }
}
