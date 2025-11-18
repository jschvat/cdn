use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceType {
    Storage,
    Edge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub service_type: ServiceType,
    pub url: String,
    pub hostname: String,
    pub port: u16,
    pub status: ServiceStatus,
    pub last_heartbeat: DateTime<Utc>,
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ServiceStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

pub struct ServiceRegistry {
    services: Arc<RwLock<HashMap<String, ServiceInfo>>>,
    heartbeat_timeout: Duration,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self {
            services: Arc::new(RwLock::new(HashMap::new())),
            heartbeat_timeout: Duration::seconds(30),
        }
    }

    /// Register or update a service
    pub fn register(&self, service_id: String, info: ServiceInfo) {
        let mut services = self.services.write().unwrap();

        if services.contains_key(&service_id) {
            info!("Service updated: {} ({})", service_id, info.url);
        } else {
            info!("Service registered: {} ({})", service_id, info.url);
        }

        services.insert(service_id, info);
    }

    /// Update heartbeat for a service
    pub fn heartbeat(&self, service_id: &str) -> bool {
        let mut services = self.services.write().unwrap();

        if let Some(service) = services.get_mut(service_id) {
            service.last_heartbeat = Utc::now();
            service.status = ServiceStatus::Healthy;
            true
        } else {
            warn!("Heartbeat received for unknown service: {}", service_id);
            false
        }
    }

    /// Get all services of a specific type
    pub fn get_services_by_type(&self, service_type: ServiceType) -> Vec<ServiceInfo> {
        let services = self.services.read().unwrap();

        services
            .values()
            .filter(|s| matches!((&s.service_type, &service_type),
                (ServiceType::Storage, ServiceType::Storage) |
                (ServiceType::Edge, ServiceType::Edge)))
            .cloned()
            .collect()
    }

    /// Get all healthy services of a specific type
    pub fn get_healthy_services(&self, service_type: ServiceType) -> Vec<ServiceInfo> {
        self.get_services_by_type(service_type)
            .into_iter()
            .filter(|s| s.status == ServiceStatus::Healthy)
            .collect()
    }

    /// Get a specific service
    pub fn get_service(&self, service_id: &str) -> Option<ServiceInfo> {
        let services = self.services.read().unwrap();
        services.get(service_id).cloned()
    }

    /// Remove a service
    pub fn deregister(&self, service_id: &str) -> bool {
        let mut services = self.services.write().unwrap();

        if services.remove(service_id).is_some() {
            info!("Service deregistered: {}", service_id);
            true
        } else {
            warn!("Attempted to deregister unknown service: {}", service_id);
            false
        }
    }

    /// Check for stale services and mark them as unhealthy
    pub fn check_health(&self) {
        let mut services = self.services.write().unwrap();
        let now = Utc::now();

        for (id, service) in services.iter_mut() {
            let time_since_heartbeat = now.signed_duration_since(service.last_heartbeat);

            if time_since_heartbeat > self.heartbeat_timeout {
                if service.status != ServiceStatus::Unhealthy {
                    warn!(
                        "Service {} marked as unhealthy (no heartbeat for {}s)",
                        id,
                        time_since_heartbeat.num_seconds()
                    );
                    service.status = ServiceStatus::Unhealthy;
                }
            } else if time_since_heartbeat > self.heartbeat_timeout / 2 {
                if service.status == ServiceStatus::Healthy {
                    warn!(
                        "Service {} marked as degraded (no heartbeat for {}s)",
                        id,
                        time_since_heartbeat.num_seconds()
                    );
                    service.status = ServiceStatus::Degraded;
                }
            }
        }
    }

    /// Get all services
    pub fn get_all_services(&self) -> HashMap<String, ServiceInfo> {
        let services = self.services.read().unwrap();
        services.clone()
    }

    /// Start background health check task
    pub fn start_health_checker(self: Arc<Self>) {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(10));

            loop {
                interval.tick().await;
                self.check_health();
            }
        });

        info!("Service registry health checker started");
    }
}

impl Default for ServiceRegistry {
    fn default() -> Self {
        Self::new()
    }
}
