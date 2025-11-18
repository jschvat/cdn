use actix_multipart::Multipart;
use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::Error as DieselError;
use futures_util::stream::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use tracing::{error, instrument, warn};
use uuid::Uuid;

use crate::job_processor::{Job, JobProcessor};
use crate::models::{File, NewFile, NewFileLocation};
use crate::notification::{self, NotificationService};
use crate::schema::files;
use crate::types::*;

use super::auth_user_id;
use super::helpers::{find_existing_file_by_checksum, sanitize_filename};
use super::storage::select_storage_node;

#[instrument(skip(query, payload, pool, config, notification_service, job_processor))]
pub async fn upload_file(
    req: HttpRequest,
    query: web::Query<UploadQuery>,
    mut payload: Multipart,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    notification_service: web::Data<NotificationService>,
    job_processor: web::Data<JobProcessor>,
) -> impl Responder {
    // Support both authenticated and anonymous uploads
    // Anonymous uploads will have owner_id = None and default to private visibility
    let owner_id = auth_user_id(&req);

    // Note: We don't check config.storage_nodes here because storage nodes
    // can also come from the database (via service registry). The actual check
    // happens in select_storage_node() which tries DB first, then config fallback.

    let mut pending_uploads = Vec::new();
    let mut deduplicated_records = Vec::new();
    let mut errors = Vec::new();

    while let Some(Ok(mut field)) = payload.next().await {
        let content_disposition = match field.content_disposition() {
            Some(cd) => cd.clone(),
            None => {
                warn!("Multipart field missing Content-Disposition header, skipping field");
                errors.push("Multipart field missing Content-Disposition header".to_string());
                continue;
            }
        };
        let filename = content_disposition.get_filename().map(sanitize_filename).unwrap_or_else(|| Uuid::new_v4().to_string());
        let mime_type = field.content_type().cloned();

        let mut hasher = Sha256::new();
        let mut file_bytes = Vec::new();
        let max_size = config.max_upload_bytes();

        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(data) => {
                    // Check if adding this chunk would exceed the limit
                    if file_bytes.len() + data.len() > max_size {
                        errors.push(format!("File '{}' exceeds maximum size of {} bytes", filename, max_size));
                        break;
                    }
                    hasher.update(&data);
                    file_bytes.extend_from_slice(&data);
                }
                Err(e) => {
                    errors.push(format!("Error reading chunk for file '{}': {}", filename, e));
                    break;
                }
            }
        }

        // Skip this file if it was too large
        if file_bytes.len() > max_size {
            continue;
        }

        let checksum = format!("{:x}", hasher.finalize());

        if let Ok(Some(existing)) = find_existing_file_by_checksum(&pool, &checksum).await {
            deduplicated_records.push(existing);
            continue;
        }

        let storage_node = match select_storage_node(&pool, &config).await {
            Some(node) => node,
            None => {
                errors.push("No storage nodes available".to_string());
                continue;
            }
        };
        let upload_url = format!("{}/chunks/{}", storage_node, checksum);

        let client = crate::http_client::get_client();
        let res = super::helpers::create_signed_request(
            client,
            reqwest::Method::PUT,
            &upload_url,
            file_bytes.to_vec(),
        )
        .send()
        .await;

        match res {
            Ok(response) if response.status().is_success() => {
                let new_file = NewFile {
                    filename,
                    filepath: checksum.clone(), // Filepath is now the checksum
                    checksum: checksum.clone(),
                    thumbnail_filepath: None, // These will be handled by a separate processing service
                    web_optimized_filepath: None,
                    compressed_filepath: None,
                    owner_user_id: owner_id,
                    visibility: if owner_id.is_some() { 1 } else { 0 }, // Unlisted for authenticated, private for anonymous
                    content_type: mime_type.as_ref().map(|m| m.to_string()),
                    file_size: Some(file_bytes.len() as i64),
                };
                pending_uploads.push((new_file, storage_node.clone(), mime_type));
            }
            Ok(response) => {
                let status = response.status();
                let text = response.text().await.unwrap_or_default();
                errors.push(format!("Storage node upload failed with status {}: {}", status, text));
            }
            Err(e) => {
                errors.push(format!("Failed to contact storage node: {}", e));
            }
        }
    }

    let mut inserted_files = Vec::new();
    for (new_file, storage_node_url, mime_type) in pending_uploads {
        let mut conn = match pool.get() {
            Ok(c) => c,
            Err(e) => {
                errors.push(format!("Could not get DB connection: {}", e));
                continue;
            }
        };

        let storage_node_url_clone = storage_node_url.clone();
        let inserted_file: Result<File, _> = web::block(move || {
            conn.transaction(|c| {
                let file = diesel::insert_into(files::table)
                    .values(&new_file)
                    .get_result::<File>(c)?;

                let new_location = NewFileLocation {
                    file_checksum: &file.checksum,
                    storage_node_url: &storage_node_url_clone,
                };

                diesel::insert_into(crate::schema::file_locations::table)
                    .values(&new_location)
                    .execute(c)?;

                Ok(file)
            })
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

        match inserted_file {
            Ok(file) => {
                let checksum = file.checksum.clone();
                let storage_node = storage_node_url.clone();
                let file_clone = file.clone();
                let job_processor_clone = job_processor.clone();
                let notification_service_clone = notification_service.clone();

                tokio::spawn(async move {
                    notification_service_clone.publish(notification::Event::FileUploaded { checksum, storage_node }).await;

                    if let Some(mime) = mime_type {
                        if mime.type_() == "image" {
                            job_processor_clone.submit(Job::ProcessImage { file: file_clone }).await;
                        }
                    }
                });
                inserted_files.push(file);
            }
            Err(e) => {
                errors.push(format!("Failed to insert file metadata: {}", e));
            }
        }
    }

    HttpResponse::Ok().json(json!({
        "inserted": inserted_files,
        "deduplicated": deduplicated_records,
        "errors": errors,
    }))
}
