use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use tracing::{error, info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceType {
    Storage,
    Edge,
}

#[derive(Debug, Serialize)]
pub struct RegisterRequest {
    pub service_type: ServiceType,
    pub url: String,
    pub hostname: String,
    pub port: u16,
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct RegisterResponse {
    pub success: bool,
    pub service_id: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct HeartbeatRequest {
    pub service_id: String,
}

#[derive(Debug, Deserialize)]
pub struct HeartbeatResponse {
    pub success: bool,
    pub message: String,
}

pub struct ServiceAnnouncer {
    registry_url: String,
    service_id: Option<String>,
    service_type: ServiceType,
    url: String,
    hostname: String,
    port: u16,
    metadata: HashMap<String, String>,
    client: Client,
}

impl ServiceAnnouncer {
    pub fn new(
        registry_url: String,
        service_type: ServiceType,
        url: String,
        hostname: String,
        port: u16,
        metadata: HashMap<String, String>,
    ) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            registry_url,
            service_id: None,
            service_type,
            url,
            hostname,
            port,
            metadata,
            client,
        }
    }

    /// Register this service with the registry
    pub async fn register(&mut self) -> Result<String, String> {
        let request = RegisterRequest {
            service_type: self.service_type.clone(),
            url: self.url.clone(),
            hostname: self.hostname.clone(),
            port: self.port,
            metadata: self.metadata.clone(),
        };

        let endpoint = format!("{}/api/registry/register", self.registry_url);

        match self.client.post(&endpoint).json(&request).send().await {
            Ok(response) => {
                if response.status().is_success() {
                    match response.json::<RegisterResponse>().await {
                        Ok(data) => {
                            info!(
                                "Successfully registered with service registry: {}",
                                data.service_id
                            );
                            self.service_id = Some(data.service_id.clone());
                            Ok(data.service_id)
                        }
                        Err(e) => {
                            let msg = format!("Failed to parse registration response: {}", e);
                            error!("{}", msg);
                            Err(msg)
                        }
                    }
                } else {
                    let status = response.status();
                    let msg = format!("Registration failed with status: {}", status);
                    error!("{}", msg);
                    Err(msg)
                }
            }
            Err(e) => {
                let msg = format!("Failed to connect to service registry: {}", e);
                warn!("{}", msg);
                Err(msg)
            }
        }
    }

    /// Send heartbeat to the registry
    pub async fn heartbeat(&self) -> Result<(), String> {
        let service_id = match &self.service_id {
            Some(id) => id.clone(),
            None => return Err("Service not registered yet".to_string()),
        };

        let request = HeartbeatRequest { service_id };
        let endpoint = format!("{}/api/registry/heartbeat", self.registry_url);

        match self.client.post(&endpoint).json(&request).send().await {
            Ok(response) => {
                if response.status().is_success() {
                    Ok(())
                } else if response.status() == reqwest::StatusCode::NOT_FOUND {
                    warn!("Service not found in registry, need to re-register");
                    Err("Service not found".to_string())
                } else {
                    let status = response.status();
                    Err(format!("Heartbeat failed with status: {}", status))
                }
            }
            Err(e) => {
                // Don't log errors on every heartbeat failure to avoid log spam
                Err(format!("Heartbeat request failed: {}", e))
            }
        }
    }

    /// Deregister from the registry
    pub async fn deregister(&self) -> Result<(), String> {
        let service_id = match &self.service_id {
            Some(id) => id.clone(),
            None => return Ok(()), // Not registered, nothing to do
        };

        let endpoint = format!("{}/api/registry/service/{}", self.registry_url, service_id);

        match self.client.delete(&endpoint).send().await {
            Ok(response) => {
                if response.status().is_success() {
                    info!("Successfully deregistered from service registry");
                    Ok(())
                } else {
                    let status = response.status();
                    warn!("Deregistration failed with status: {}", status);
                    Ok(()) // Don't return error, we're shutting down anyway
                }
            }
            Err(e) => {
                warn!("Failed to deregister from service registry: {}", e);
                Ok(()) // Don't return error, we're shutting down anyway
            }
        }
    }

    /// Start the heartbeat loop in the background
    pub fn start_heartbeat_loop(mut self) {
        tokio::spawn(async move {
            // Initial registration
            let mut retry_count = 0;
            while retry_count < 5 {
                match self.register().await {
                    Ok(_) => break,
                    Err(e) => {
                        warn!("Registration attempt {} failed: {}", retry_count + 1, e);
                        retry_count += 1;
                        if retry_count < 5 {
                            tokio::time::sleep(Duration::from_secs(5)).await;
                        }
                    }
                }
            }

            if retry_count >= 5 {
                error!("Failed to register after 5 attempts, giving up");
                return;
            }

            // Heartbeat loop - every 10 seconds
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            let mut consecutive_failures = 0;

            loop {
                interval.tick().await;

                match self.heartbeat().await {
                    Ok(_) => {
                        consecutive_failures = 0;
                    }
                    Err(e) => {
                        consecutive_failures += 1;

                        if e.contains("Service not found") {
                            // Re-register
                            info!("Re-registering with service registry");
                            match self.register().await {
                                Ok(_) => {
                                    consecutive_failures = 0;
                                }
                                Err(e) => {
                                    error!("Failed to re-register: {}", e);
                                }
                            }
                        } else if consecutive_failures >= 6 {
                            // After 6 failures (1 minute), log a warning
                            warn!(
                                "Heartbeat has failed {} times: {}",
                                consecutive_failures, e
                            );
                            // Try to re-register
                            if let Err(e) = self.register().await {
                                error!("Failed to re-register after heartbeat failures: {}", e);
                            } else {
                                consecutive_failures = 0;
                            }
                        }
                    }
                }
            }
        });

        info!("Service announcement and heartbeat loop started");
    }
}
