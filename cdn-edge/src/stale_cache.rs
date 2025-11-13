/// Stale-While-Revalidate Cache
///
/// Serves stale content immediately while fetching fresh content in the
/// background. This eliminates cache-miss latency penalties.

use dashmap::DashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::fs;
use tracing::{debug, info, warn};

#[derive(Clone, Debug)]
struct CacheEntry {
    path: PathBuf,
    created_at: SystemTime,
    last_validated: SystemTime,
    size_bytes: u64,
}

pub struct StaleCacheManager {
    /// Track cache entries with metadata
    entries: Arc<DashMap<String, CacheEntry>>,
    /// Time-to-live before considering entry stale
    ttl: Duration,
    /// Maximum time to serve stale content
    stale_while_revalidate: Duration,
}

impl StaleCacheManager {
    pub fn new(ttl_seconds: u64, stale_while_revalidate_seconds: u64) -> Self {
        Self {
            entries: Arc::new(DashMap::new()),
            ttl: Duration::from_secs(ttl_seconds),
            stale_while_revalidate: Duration::from_secs(stale_while_revalidate_seconds),
        }
    }

    /// Register a cached file
    pub async fn register(&self, key: &str, cache_path: &Path) {
        if let Ok(metadata) = fs::metadata(cache_path).await {
            let entry = CacheEntry {
                path: cache_path.to_path_buf(),
                created_at: metadata
                    .created()
                    .or_else(|_| metadata.modified())
                    .unwrap_or_else(|_| SystemTime::now()),
                last_validated: SystemTime::now(),
                size_bytes: metadata.len(),
            };

            self.entries.insert(key.to_string(), entry);
            debug!("Registered cache entry: {}", key);
        }
    }

    /// Check cache status for a file
    pub fn check_status(&self, key: &str, cache_path: &Path) -> CacheStatus {
        // If file doesn't exist, it's a miss
        if !cache_path.exists() {
            return CacheStatus::Miss;
        }

        // If not tracked, register it as fresh
        let Some(entry) = self.entries.get(key) else {
            return CacheStatus::Fresh;
        };

        let age = SystemTime::now()
            .duration_since(entry.last_validated)
            .unwrap_or(Duration::ZERO);

        if age < self.ttl {
            // Fresh cache
            CacheStatus::Fresh
        } else if age < (self.ttl + self.stale_while_revalidate) {
            // Stale but still servable
            CacheStatus::StaleButServable
        } else {
            // Too stale, must revalidate before serving
            CacheStatus::TooStale
        }
    }

    /// Register a new cache entry
    pub fn register_cache(&self, key: String, path: PathBuf) {
        let now = SystemTime::now();
        self.entries.insert(
            key.clone(),
            CacheEntry {
                path,
                created_at: now,
                last_validated: now,
                size_bytes: 0, // Will be updated by cleanup
            },
        );
        debug!("Registered cache entry: {}", key);
    }

    /// Mark entry as revalidated
    pub fn mark_revalidated(&self, key: &str) {
        if let Some(mut entry) = self.entries.get_mut(key) {
            entry.last_validated = SystemTime::now();
            debug!("Marked as revalidated: {}", key);
        }
    }

    /// Trigger background revalidation
    pub fn revalidate_in_background<F, Fut>(&self, key: String, revalidate_fn: F)
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<(), String>> + Send + 'static,
    {
        let entries = self.entries.clone();

        tokio::spawn(async move {
            info!("Background revalidation started for: {}", key);

            match revalidate_fn().await {
                Ok(()) => {
                    // Mark as revalidated
                    if let Some(mut entry) = entries.get_mut(&key) {
                        entry.last_validated = SystemTime::now();
                    }
                    info!("Background revalidation completed for: {}", key);
                }
                Err(e) => {
                    warn!("Background revalidation failed for {}: {}", key, e);
                }
            }
        });
    }

    /// Remove entry from tracking
    pub fn remove(&self, key: &str) {
        self.entries.remove(key);
    }

    /// Get cache statistics
    pub fn stats(&self) -> CacheStats {
        let mut total_size = 0;
        let mut fresh_count = 0;
        let mut stale_count = 0;

        let now = SystemTime::now();

        for entry in self.entries.iter() {
            total_size += entry.size_bytes;

            let age = now
                .duration_since(entry.last_validated)
                .unwrap_or(Duration::ZERO);

            if age < self.ttl {
                fresh_count += 1;
            } else {
                stale_count += 1;
            }
        }

        CacheStats {
            total_entries: self.entries.len(),
            fresh_entries: fresh_count,
            stale_entries: stale_count,
            total_size_bytes: total_size,
        }
    }

    /// Cleanup expired entries (from tracking only, files handled by cache cleanup worker)
    pub fn cleanup_expired(&self) {
        let mut to_remove = Vec::new();
        let now = SystemTime::now();

        for entry in self.entries.iter() {
            let age = now
                .duration_since(entry.last_validated)
                .unwrap_or(Duration::ZERO);

            if age > (self.ttl + self.stale_while_revalidate) {
                to_remove.push(entry.key().clone());
            }
        }

        for key in to_remove {
            self.entries.remove(&key);
            debug!("Removed expired cache entry from tracking: {}", key);
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum CacheStatus {
    Miss,
    Fresh,
    StaleButServable,
    TooStale,
}

#[derive(Debug)]
pub struct CacheStats {
    pub total_entries: usize,
    pub fresh_entries: usize,
    pub stale_entries: usize,
    pub total_size_bytes: u64,
}
