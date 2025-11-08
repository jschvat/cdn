use chrono::Utc;
use serde::Deserialize;
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct QueueJob {
    bucket: String,
    endpoint: Option<String>,
    region: Option<String>,
    prefix: Option<String>,
    access_key: Option<String>,
    checksum: String,
    remote_key: String,
    local_path: String,
    queued_at: Option<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let queue_dir = PathBuf::from(env::var("OBJECT_STORAGE_QUEUE_DIR")?);
    let poll_ms = env::var("OBJECT_STORAGE_WORKER_POLL_MS")
        .ok()
        .and_then(|val| val.parse::<u64>().ok())
        .unwrap_or(2_000);

    println!(
        "[object-storage-worker] watching {} (poll={}ms)",
        queue_dir.display(),
        poll_ms
    );

    loop {
        if let Err(err) = process_queue(&queue_dir) {
            eprintln!("[object-storage-worker] error: {err}");
        }

        thread::sleep(Duration::from_millis(poll_ms));
    }
}

fn process_queue(queue_dir: &PathBuf) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(queue_dir)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .map(|ext| ext == "json")
                .unwrap_or(false)
        })
        .collect();

    entries.sort_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());

    for entry in entries {
        let path = entry.path();
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(err) => {
                eprintln!(
                    "[object-storage-worker] failed reading {}: {}",
                    path.display(),
                    err
                );
                continue;
            }
        };

        let job: QueueJob = match serde_json::from_str(&contents) {
            Ok(job) => job,
            Err(err) => {
                eprintln!(
                    "[object-storage-worker] invalid JSON {}: {}",
                    path.display(),
                    err
                );
                continue;
            }
        };

        println!(
            "[{}] uploading {} to bucket {} as {} (endpoint={:?}, region={:?}, prefix={:?}, access_key_present={}, checksum={}, queued_at={:?})",
            Utc::now().to_rfc3339(),
            job.local_path,
            job.bucket,
            job.remote_key,
            job.endpoint,
            job.region,
            job.prefix,
            job.access_key.is_some(),
            job.checksum,
            job.queued_at,
        );

        // Real upload logic would go here. For now we simulate success and remove the job file.
        if let Err(err) = fs::remove_file(&path) {
            eprintln!(
                "[object-storage-worker] failed removing {}: {}",
                path.display(),
                err
            );
        }
    }

    Ok(())
}
