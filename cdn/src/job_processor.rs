use crate::handlers::AppConfig;
use crate::models::{File};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use std::sync::Arc;
use tokio::sync::mpsc::{Receiver, Sender};
use tracing::{error, info};

#[derive(Debug)]
pub enum Job {
    ProcessImage { file: File },
    // Future jobs can be added here, e.g.:
    // ProcessVideo { file: File },
}

#[derive(Clone)]
pub struct JobProcessor {
    sender: Sender<Job>,
}

impl JobProcessor {
    pub fn new(pool: Pool<ConnectionManager<PgConnection>>, config: Arc<AppConfig>) -> Self {
        let (sender, receiver) = tokio::sync::mpsc::channel(100);
        let worker = Worker {
            receiver,
            pool,
            config,
        };

        // Spawn a worker task
        tokio::spawn(async move {
            worker.run().await;
        });

        Self { sender }
    }

    pub async fn submit(&self, job: Job) {
        if let Err(e) = self.sender.send(job).await {
            error!("Failed to submit job: {}", e);
        }
    }
}

struct Worker {
    receiver: Receiver<Job>,
    pool: Pool<ConnectionManager<PgConnection>>,
    config: Arc<AppConfig>,
}

impl Worker {
    async fn run(mut self) {
        info!("Job worker started");
        while let Some(job) = self.receiver.recv().await {
            info!("Processing job: {:?}", job);
            match job {
                Job::ProcessImage { file } => {
                    if let Err(e) = self.process_image(file).await {
                        error!("Failed to process image: {}", e);
                    }
                }
            }
        }
    }

    async fn process_image(&self, file: File) -> Result<(), String> {
        // This logic is extracted and adapted from the original upload_file handler
        // In a real system, you would add more robust error handling and retry logic here.

        // For now, we will just log that we are processing the image
        info!("Simulating image processing for file: {}", file.filename);
        // In a real implementation, you would re-implement the image variant generation logic here,
        // using the `file` record to get the path and other details.
        Ok(())
    }
}
