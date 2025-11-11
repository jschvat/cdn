use moka::future::Cache;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use serde::{Deserialize, Serialize};

/// Cached file metadata to avoid repeated DB and filesystem lookups
#[derive(Clone, Debug)]
pub struct CachedFileMetadata {
    pub id: i32,
    pub filename: String,
    pub filepath: PathBuf,
    pub checksum: String,
    pub owner_user_id: Option<i32>,
    pub visibility: i16,
    pub file_size: Option<u64>,
}

/// High-performance caching layer for file metadata
#[derive(Clone)]
pub struct FileCache {
    /// LRU cache for file metadata by file ID
    file_metadata: Cache<i32, Arc<CachedFileMetadata>>,

    /// LRU cache for file ID lookup by checksum (for deduplication)
    checksum_to_id: Cache<String, i32>,

    /// LRU cache for short link slug resolution
    slug_to_target: Cache<String, (Option<i32>, Option<i32>)>,

    /// Cache performance metrics
    metrics: Arc<CacheMetrics>,
}

/// Cache performance metrics
#[derive(Debug, Default)]
pub struct CacheMetrics {
    /// Total cache hits across all caches
    pub hits: AtomicU64,
    /// Total cache misses across all caches
    pub misses: AtomicU64,
    /// File metadata cache hits
    pub file_hits: AtomicU64,
    /// File metadata cache misses
    pub file_misses: AtomicU64,
    /// Checksum cache hits
    pub checksum_hits: AtomicU64,
    /// Checksum cache misses
    pub checksum_misses: AtomicU64,
    /// Slug cache hits
    pub slug_hits: AtomicU64,
    /// Slug cache misses
    pub slug_misses: AtomicU64,
    /// Cache invalidations
    pub invalidations: AtomicU64,
    /// Cache warmup operations
    pub warmups: AtomicU64,
}

impl FileCache {
    /// Create a new file cache with configurable capacity
    pub fn new(max_capacity: u64, ttl_seconds: u64) -> Self {
        Self {
            file_metadata: Cache::builder()
                .max_capacity(max_capacity)
                .time_to_live(Duration::from_secs(ttl_seconds))
                .time_to_idle(Duration::from_secs(ttl_seconds / 2))
                .build(),

            checksum_to_id: Cache::builder()
                .max_capacity(max_capacity * 2)
                .time_to_live(Duration::from_secs(ttl_seconds))
                .build(),

            slug_to_target: Cache::builder()
                .max_capacity(max_capacity / 2)
                .time_to_live(Duration::from_secs(ttl_seconds))
                .build(),

            metrics: Arc::new(CacheMetrics::default()),
        }
    }

    /// Get file metadata by ID with hit/miss tracking
    pub async fn get_file_metadata(&self, file_id: i32) -> Option<Arc<CachedFileMetadata>> {
        let result = self.file_metadata.get(&file_id).await;
        if result.is_some() {
            self.metrics.file_hits.fetch_add(1, Ordering::Relaxed);
            self.metrics.hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.metrics.file_misses.fetch_add(1, Ordering::Relaxed);
            self.metrics.misses.fetch_add(1, Ordering::Relaxed);
        }
        result
    }

    /// Store file metadata in cache
    pub async fn set_file_metadata(&self, metadata: CachedFileMetadata) {
        let file_id = metadata.id;
        let checksum = metadata.checksum.clone();
        let metadata = Arc::new(metadata);

        self.file_metadata.insert(file_id, metadata).await;
        self.checksum_to_id.insert(checksum, file_id).await;
    }

    /// Get file ID by checksum (for deduplication) with hit/miss tracking
    pub async fn get_file_id_by_checksum(&self, checksum: &str) -> Option<i32> {
        let result = self.checksum_to_id.get(checksum).await;
        if result.is_some() {
            self.metrics.checksum_hits.fetch_add(1, Ordering::Relaxed);
            self.metrics.hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.metrics.checksum_misses.fetch_add(1, Ordering::Relaxed);
            self.metrics.misses.fetch_add(1, Ordering::Relaxed);
        }
        result
    }

    /// Store checksum to file ID mapping
    pub async fn set_checksum_mapping(&self, checksum: String, file_id: i32) {
        self.checksum_to_id.insert(checksum, file_id).await;
    }

    /// Get short link target (file_id, variant_id) with hit/miss tracking
    pub async fn get_short_link_target(&self, slug: &str) -> Option<(Option<i32>, Option<i32>)> {
        let result = self.slug_to_target.get(slug).await;
        if result.is_some() {
            self.metrics.slug_hits.fetch_add(1, Ordering::Relaxed);
            self.metrics.hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.metrics.slug_misses.fetch_add(1, Ordering::Relaxed);
            self.metrics.misses.fetch_add(1, Ordering::Relaxed);
        }
        result
    }

    /// Store short link target
    pub async fn set_short_link_target(&self, slug: String, file_id: Option<i32>, variant_id: Option<i32>) {
        self.slug_to_target.insert(slug, (file_id, variant_id)).await;
    }

    /// Invalidate file metadata cache entry
    pub async fn invalidate_file(&self, file_id: i32) {
        self.file_metadata.invalidate(&file_id).await;
        self.metrics.invalidations.fetch_add(1, Ordering::Relaxed);
    }

    /// Invalidate file by checksum (useful when file content changes)
    pub async fn invalidate_by_checksum(&self, checksum: &str) {
        self.checksum_to_id.invalidate(checksum).await;
        self.metrics.invalidations.fetch_add(1, Ordering::Relaxed);
    }

    /// Invalidate both file metadata and checksum mapping
    pub async fn invalidate_file_completely(&self, file_id: i32, checksum: &str) {
        self.file_metadata.invalidate(&file_id).await;
        self.checksum_to_id.invalidate(checksum).await;
        self.metrics.invalidations.fetch_add(2, Ordering::Relaxed);
    }

    /// Batch invalidate multiple files
    pub async fn invalidate_files_batch(&self, file_ids: Vec<i32>) {
        for file_id in file_ids {
            self.file_metadata.invalidate(&file_id).await;
            self.metrics.invalidations.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Invalidate short link cache entry
    pub async fn invalidate_slug(&self, slug: &str) {
        self.slug_to_target.invalidate(slug).await;
        self.metrics.invalidations.fetch_add(1, Ordering::Relaxed);
    }

    /// Batch invalidate multiple slugs
    pub async fn invalidate_slugs_batch(&self, slugs: Vec<String>) {
        for slug in slugs {
            self.slug_to_target.invalidate(&slug).await;
            self.metrics.invalidations.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Clear all caches (nuclear option for cache consistency issues)
    pub fn clear_all(&self) {
        self.file_metadata.invalidate_all();
        self.checksum_to_id.invalidate_all();
        self.slug_to_target.invalidate_all();
        // Note: metrics counters are not reset, only cache contents are cleared
    }

    /// Warm cache with a batch of file metadata (for popular/frequently accessed files)
    pub async fn warm_cache(&self, files: Vec<CachedFileMetadata>) {
        for file in files {
            let file_id = file.id;
            let checksum = file.checksum.clone();
            let metadata = Arc::new(file);

            self.file_metadata.insert(file_id, Arc::clone(&metadata)).await;
            self.checksum_to_id.insert(checksum, file_id).await;
            self.metrics.warmups.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Warm cache with a single file metadata entry
    pub async fn warm_file(&self, file: CachedFileMetadata) {
        let file_id = file.id;
        let checksum = file.checksum.clone();
        let metadata = Arc::new(file);

        self.file_metadata.insert(file_id, Arc::clone(&metadata)).await;
        self.checksum_to_id.insert(checksum, file_id).await;
        self.metrics.warmups.fetch_add(1, Ordering::Relaxed);
    }

    /// Get cache statistics
    pub fn stats(&self) -> CacheStats {
        let hits = self.metrics.hits.load(Ordering::Relaxed);
        let misses = self.metrics.misses.load(Ordering::Relaxed);
        let total_requests = hits + misses;
        let hit_rate = if total_requests > 0 {
            (hits as f64 / total_requests as f64) * 100.0
        } else {
            0.0
        };

        CacheStats {
            file_metadata_size: self.file_metadata.entry_count(),
            checksum_cache_size: self.checksum_to_id.entry_count(),
            slug_cache_size: self.slug_to_target.entry_count(),
            total_hits: hits,
            total_misses: misses,
            hit_rate,
            file_hits: self.metrics.file_hits.load(Ordering::Relaxed),
            file_misses: self.metrics.file_misses.load(Ordering::Relaxed),
            checksum_hits: self.metrics.checksum_hits.load(Ordering::Relaxed),
            checksum_misses: self.metrics.checksum_misses.load(Ordering::Relaxed),
            slug_hits: self.metrics.slug_hits.load(Ordering::Relaxed),
            slug_misses: self.metrics.slug_misses.load(Ordering::Relaxed),
            invalidations: self.metrics.invalidations.load(Ordering::Relaxed),
            warmups: self.metrics.warmups.load(Ordering::Relaxed),
        }
    }

    /// Get direct access to metrics for monitoring/export
    pub fn metrics(&self) -> Arc<CacheMetrics> {
        Arc::clone(&self.metrics)
    }
}

impl Default for FileCache {
    fn default() -> Self {
        // Default: cache up to 10,000 files with 5 minute TTL
        Self::new(10_000, 300)
    }
}

#[derive(Debug)]
pub struct CacheStats {
    pub file_metadata_size: u64,
    pub checksum_cache_size: u64,
    pub slug_cache_size: u64,
    pub total_hits: u64,
    pub total_misses: u64,
    pub hit_rate: f64,
    pub file_hits: u64,
    pub file_misses: u64,
    pub checksum_hits: u64,
    pub checksum_misses: u64,
    pub slug_hits: u64,
    pub slug_misses: u64,
    pub invalidations: u64,
    pub warmups: u64,
}

/// Cache invalidation events for distributed coordination
/// These can be serialized and sent over pub/sub systems (Redis, NATS, etc.)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CacheInvalidationEvent {
    /// Invalidate a single file by ID
    InvalidateFile {
        file_id: i32,
    },
    /// Invalidate by checksum
    InvalidateChecksum {
        checksum: String,
    },
    /// Invalidate both file and checksum together
    InvalidateFileComplete {
        file_id: i32,
        checksum: String,
    },
    /// Invalidate multiple files at once
    InvalidateFilesBatch {
        file_ids: Vec<i32>,
    },
    /// Invalidate a short link slug
    InvalidateSlug {
        slug: String,
    },
    /// Invalidate multiple slugs
    InvalidateSlugsBatch {
        slugs: Vec<String>,
    },
    /// Clear all caches (use sparingly)
    ClearAll,
}

impl FileCache {
    /// Handle a cache invalidation event from an external source
    /// This is useful for distributed cache coordination across multiple CDN nodes
    pub async fn handle_invalidation_event(&self, event: CacheInvalidationEvent) {
        match event {
            CacheInvalidationEvent::InvalidateFile { file_id } => {
                self.invalidate_file(file_id).await;
            }
            CacheInvalidationEvent::InvalidateChecksum { checksum } => {
                self.invalidate_by_checksum(&checksum).await;
            }
            CacheInvalidationEvent::InvalidateFileComplete { file_id, checksum } => {
                self.invalidate_file_completely(file_id, &checksum).await;
            }
            CacheInvalidationEvent::InvalidateFilesBatch { file_ids } => {
                self.invalidate_files_batch(file_ids).await;
            }
            CacheInvalidationEvent::InvalidateSlug { slug } => {
                self.invalidate_slug(&slug).await;
            }
            CacheInvalidationEvent::InvalidateSlugsBatch { slugs } => {
                self.invalidate_slugs_batch(slugs).await;
            }
            CacheInvalidationEvent::ClearAll => {
                self.clear_all();
            }
        }
    }

    /// Create an invalidation event for a file (for broadcasting to other nodes)
    pub fn create_file_invalidation_event(file_id: i32) -> CacheInvalidationEvent {
        CacheInvalidationEvent::InvalidateFile { file_id }
    }

    /// Create a complete file invalidation event (for broadcasting)
    pub fn create_complete_invalidation_event(file_id: i32, checksum: String) -> CacheInvalidationEvent {
        CacheInvalidationEvent::InvalidateFileComplete { file_id, checksum }
    }
}
