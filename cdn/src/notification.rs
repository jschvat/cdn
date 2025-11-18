use serde::Serialize;
use std::sync::{Arc, Mutex};
use tracing::{info, warn};

#[derive(Clone, Serialize, Debug)]
pub enum Event {
    FileUploaded {
        checksum: String,
        storage_node: String,
    },
    FileDeleted {
        checksum: String,
    },
}

#[derive(Clone, Default)]
pub struct NotificationService {
    subscribers: Arc<Mutex<Vec<String>>>,
}

impl NotificationService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, url: String) {
        let mut subscribers = match self.subscribers.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                warn!("Mutex poisoned in subscribe(), recovering");
                poisoned.into_inner()
            }
        };
        info!("New subscriber to notification service: {}", url);
        subscribers.push(url);
    }

    pub async fn publish(&self, event: Event) {
        let subscribers = match self.subscribers.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => {
                warn!("Mutex poisoned in publish(), recovering");
                poisoned.into_inner().clone()
            }
        };
        if subscribers.is_empty() {
            return;
        }

        info!("Publishing event: {:?}", event);
        let client = crate::http_client::get_client();

        for subscriber in subscribers {
            let res = client.post(&subscriber).json(&event).send().await;
            if let Err(e) = res {
                warn!("Failed to send event to subscriber {}: {}", subscriber, e);
            }
        }
    }
}
