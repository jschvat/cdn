/// Edge Server Management
///
/// Manages edge servers, their health status, and geographic routing

use crate::logging::LogCategory;
use dashmap::DashMap;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeoLocation {
    pub latitude: f64,
    pub longitude: f64,
}

impl GeoLocation {
    pub fn from_string(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split(',').collect();
        if parts.len() == 2 {
            let latitude = parts[0].trim().parse().ok()?;
            let longitude = parts[1].trim().parse().ok()?;
            Some(Self {
                latitude,
                longitude,
            })
        } else {
            None
        }
    }

    /// Calculate distance to another location using Haversine formula (in kilometers)
    pub fn distance_to(&self, other: &GeoLocation) -> f64 {
        let r = 6371.0; // Earth's radius in kilometers

        let lat1 = self.latitude.to_radians();
        let lat2 = other.latitude.to_radians();
        let delta_lat = (other.latitude - self.latitude).to_radians();
        let delta_lon = (other.longitude - self.longitude).to_radians();

        let a = (delta_lat / 2.0).sin().powi(2)
            + lat1.cos() * lat2.cos() * (delta_lon / 2.0).sin().powi(2);
        let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());

        r * c
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EdgeServerInfo {
    pub edge_id: String,
    pub base_url: String,
    pub geo_location: Option<GeoLocation>,
    pub last_heartbeat: SystemTime,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_hit_rate: f64,
    pub uptime_seconds: u64,
    pub status: EdgeStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum EdgeStatus {
    Healthy,
    Degraded,
    Offline,
}

impl EdgeServerInfo {
    pub fn is_healthy(&self) -> bool {
        self.status == EdgeStatus::Healthy
    }

    pub fn time_since_heartbeat(&self) -> Duration {
        SystemTime::now()
            .duration_since(self.last_heartbeat)
            .unwrap_or(Duration::from_secs(u64::MAX))
    }
}

pub struct EdgeManager {
    edges: DashMap<String, EdgeServerInfo>,
    config_edges: RwLock<Vec<String>>,
}

impl EdgeManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            edges: DashMap::new(),
            config_edges: RwLock::new(Vec::new()),
        })
    }

    /// Initialize edge servers from configuration
    pub fn init_from_config(&self, edge_urls: Vec<String>) {
        crate::cdn_log_info!(LogCategory::Edge, "Initializing {} edge servers from configuration", edge_urls.len());

        for url in &edge_urls {
            let edge_id = Self::extract_edge_id(url);
            self.edges.insert(
                edge_id.clone(),
                EdgeServerInfo {
                    edge_id,
                    base_url: url.clone(),
                    geo_location: None,
                    last_heartbeat: SystemTime::now(),
                    cache_hits: 0,
                    cache_misses: 0,
                    cache_hit_rate: 0.0,
                    uptime_seconds: 0,
                    status: EdgeStatus::Healthy,
                },
            );
        }

        *self.config_edges.write() = edge_urls;
    }

    fn extract_edge_id(url: &str) -> String {
        // Extract edge ID from URL (use hostname or full URL as fallback)
        url.split("//")
            .last()
            .and_then(|s| s.split('/').next())
            .unwrap_or(url)
            .replace(':', "-")
            .replace('.', "-")
    }

    /// Update edge server health status
    pub fn update_health(&self, edge_id: String, health_data: HealthReport) {
        let geo_location = health_data.geo_location.as_ref()
            .and_then(|s| GeoLocation::from_string(s));

        self.edges
            .entry(edge_id.clone())
            .and_modify(|info| {
                info.last_heartbeat = SystemTime::now();
                info.cache_hits = health_data.cache_hits;
                info.cache_misses = health_data.cache_misses;
                info.cache_hit_rate = health_data.cache_hit_rate;
                info.uptime_seconds = health_data.uptime_seconds;
                info.geo_location = geo_location.clone();
                info.status = EdgeStatus::Healthy;
            })
            .or_insert_with(|| EdgeServerInfo {
                edge_id: edge_id.clone(),
                base_url: format!("http://{}", edge_id), // Placeholder
                geo_location: geo_location.clone(),
                last_heartbeat: SystemTime::now(),
                cache_hits: health_data.cache_hits,
                cache_misses: health_data.cache_misses,
                cache_hit_rate: health_data.cache_hit_rate,
                uptime_seconds: health_data.uptime_seconds,
                status: EdgeStatus::Healthy,
            });
    }

    /// Mark edge servers as offline if they haven't reported in a while
    pub fn check_edge_health(&self) {
        let timeout = Duration::from_secs(90); // 3x health check interval

        for mut entry in self.edges.iter_mut() {
            let info = entry.value_mut();
            if info.time_since_heartbeat() > timeout {
                info.status = EdgeStatus::Offline;
            }
        }
    }

    /// Get the nearest edge server to a given location
    pub fn get_nearest_edge(&self, location: &GeoLocation) -> Option<EdgeServerInfo> {
        let healthy_edges: Vec<EdgeServerInfo> = self
            .edges
            .iter()
            .map(|entry| entry.value().clone())
            .filter(|info| info.is_healthy() && info.geo_location.is_some())
            .collect();

        if healthy_edges.is_empty() {
            return self.get_fallback_edge();
        }

        healthy_edges
            .into_iter()
            .min_by(|a, b| {
                let dist_a = a.geo_location.as_ref().unwrap().distance_to(location);
                let dist_b = b.geo_location.as_ref().unwrap().distance_to(location);
                dist_a
                    .partial_cmp(&dist_b)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    /// Get any healthy edge server
    pub fn get_any_healthy_edge(&self) -> Option<EdgeServerInfo> {
        self.edges
            .iter()
            .find(|entry| entry.value().is_healthy())
            .map(|entry| entry.value().clone())
    }

    /// Get fallback edge (first configured edge, even if offline)
    pub fn get_fallback_edge(&self) -> Option<EdgeServerInfo> {
        let config_edges = self.config_edges.read();
        config_edges
            .first()
            .and_then(|url| {
                let edge_id = Self::extract_edge_id(url);
                self.edges.get(&edge_id).map(|entry| entry.value().clone())
            })
    }

    /// Get all edge servers
    pub fn get_all_edges(&self) -> Vec<EdgeServerInfo> {
        self.edges.iter().map(|entry| entry.value().clone()).collect()
    }

    /// Get all healthy edge servers
    pub fn get_healthy_edges(&self) -> Vec<EdgeServerInfo> {
        self.edges
            .iter()
            .map(|entry| entry.value().clone())
            .filter(|info| info.is_healthy())
            .collect()
    }
}

#[derive(Debug, Deserialize)]
pub struct HealthReport {
    pub edge_id: String,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_hit_rate: f64,
    pub uptime_seconds: u64,
    pub geo_location: Option<String>,
    pub status: Option<String>,
}

/// Background task to check edge server health
pub async fn run_edge_health_checker(manager: Arc<EdgeManager>) {
    crate::cdn_log_info!(LogCategory::Edge, "Edge health checker started");
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        manager.check_edge_health();
    }
}
