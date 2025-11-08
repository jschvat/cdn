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
        let mut subscribers = self.subscribers.lock().unwrap();
        info!("New subscriber to notification service: {}", url);
        subscribers.push(url);
    }

    pub async fn publish(&self, event: Event) {
        let subscribers = self.subscribers.lock().unwrap().clone();
        if subscribers.is_empty() {
            return;
        }

        info!("Publishing event: {:?}", event);
        let client = reqwest::Client::new();

        for subscriber in subscribers {
            let res = client.post(&subscriber).json(&event).send().await;
            if let Err(e) = res {
                warn!("Failed to send event to subscriber {}: {}", subscriber, e);
            }
        }
    }
}
