use moka::future::Cache;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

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
        }
    }

    /// Get file metadata by ID
    pub async fn get_file_metadata(&self, file_id: i32) -> Option<Arc<CachedFileMetadata>> {
        self.file_metadata.get(&file_id).await
    }

    /// Store file metadata in cache
    pub async fn set_file_metadata(&self, metadata: CachedFileMetadata) {
        let file_id = metadata.id;
        let checksum = metadata.checksum.clone();
        let metadata = Arc::new(metadata);

        self.file_metadata.insert(file_id, metadata).await;
        self.checksum_to_id.insert(checksum, file_id).await;
    }

    /// Get file ID by checksum (for deduplication)
    pub async fn get_file_id_by_checksum(&self, checksum: &str) -> Option<i32> {
        self.checksum_to_id.get(checksum).await
    }

    /// Store checksum to file ID mapping
    pub async fn set_checksum_mapping(&self, checksum: String, file_id: i32) {
        self.checksum_to_id.insert(checksum, file_id).await;
    }

    /// Get short link target (file_id, variant_id)
    pub async fn get_short_link_target(&self, slug: &str) -> Option<(Option<i32>, Option<i32>)> {
        self.slug_to_target.get(slug).await
    }

    /// Store short link target
    pub async fn set_short_link_target(&self, slug: String, file_id: Option<i32>, variant_id: Option<i32>) {
        self.slug_to_target.insert(slug, (file_id, variant_id)).await;
    }

    /// Invalidate file metadata cache entry
    pub async fn invalidate_file(&self, file_id: i32) {
        self.file_metadata.invalidate(&file_id).await;
    }

    /// Invalidate short link cache entry
    pub async fn invalidate_slug(&self, slug: &str) {
        self.slug_to_target.invalidate(slug).await;
    }

    /// Get cache statistics
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            file_metadata_size: self.file_metadata.entry_count(),
            checksum_cache_size: self.checksum_to_id.entry_count(),
            slug_cache_size: self.slug_to_target.entry_count(),
        }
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
}
