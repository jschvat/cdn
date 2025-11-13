/// Request Coalescing - Prevents Thundering Herd
///
/// When multiple clients request the same uncached file simultaneously,
/// only one request is sent to the origin. Other requests wait and share
/// the response, preventing origin overload.

use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::{debug, info, warn};

type CoalesceResult = Result<Arc<Vec<u8>>, String>;

/// Manages in-flight requests to prevent duplicate origin fetches
pub struct RequestCoalescer {
    /// Map of path -> broadcast channel for sharing responses
    in_flight: Arc<DashMap<String, broadcast::Sender<CoalesceResult>>>,
}

impl RequestCoalescer {
    pub fn new() -> Self {
        Self {
            in_flight: Arc::new(DashMap::new()),
        }
    }

    /// Get file with request coalescing
    ///
    /// If another request for the same file is in-flight, this will wait
    /// for that request to complete and share the result.
    pub async fn coalesce<F, Fut>(
        &self,
        path: &str,
        fetch_fn: F,
    ) -> Result<Arc<Vec<u8>>, String>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, String>>,
    {
        // Check if request is already in-flight
        if let Some(tx) = self.in_flight.get(path) {
            debug!("Request coalescing: joining in-flight request for {}", path);
            let mut rx = tx.subscribe();

            // Wait for the in-flight request to complete
            match rx.recv().await {
                Ok(result) => {
                    info!("Request coalescing: received shared result for {}", path);
                    return result;
                }
                Err(_) => {
                    warn!("Request coalescing: channel closed, fetching independently for {}", path);
                    // Channel closed, fall through to fetch independently
                }
            }
        }

        // No in-flight request, create a new channel
        let (tx, _rx) = broadcast::channel(16);

        // Insert into in-flight map
        self.in_flight.insert(path.to_string(), tx.clone());

        info!("Request coalescing: initiating new request for {}", path);

        // Fetch from origin
        let result = match fetch_fn().await {
            Ok(data) => {
                let arc_data = Arc::new(data);
                Ok(arc_data.clone())
            }
            Err(e) => Err(e),
        };

        // Broadcast result to all waiting requests
        let broadcast_result = result.clone();
        let _ = tx.send(broadcast_result);

        // Remove from in-flight map
        self.in_flight.remove(path);

        result
    }

    /// Get statistics about in-flight requests
    pub fn stats(&self) -> CoalescerStats {
        CoalescerStats {
            in_flight_count: self.in_flight.len(),
        }
    }
}

#[derive(Debug)]
pub struct CoalescerStats {
    pub in_flight_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn test_request_coalescing() {
        let coalescer = Arc::new(RequestCoalescer::new());
        let fetch_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        // Spawn 10 concurrent requests for the same file
        let mut handles = vec![];
        for i in 0..10 {
            let coalescer = coalescer.clone();
            let fetch_count = fetch_count.clone();

            let handle = tokio::spawn(async move {
                coalescer
                    .coalesce("test-file.txt", || async {
                        // Simulate slow origin fetch
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        fetch_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Ok(format!("data-{}", i).into_bytes())
                    })
                    .await
            });

            handles.push(handle);
        }

        // Wait for all requests
        for handle in handles {
            let result = handle.await.unwrap();
            assert!(result.is_ok());
        }

        // Only ONE origin fetch should have occurred
        assert_eq!(fetch_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
