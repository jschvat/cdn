use actix_web::{web, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::OptionalExtension;
use serde_json::json;
use tracing::{error, info, instrument};

use crate::auth::UserAuth;
use crate::job_processor::{Job, JobProcessor};
use crate::models::File;
use crate::schema::files;

use super::is_owner;

/// Admin endpoint to manually reprocess an image (regenerate variants)
#[instrument(skip(pool, job_processor))]
pub async fn reprocess_image(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    job_processor: web::Data<JobProcessor>,
    auth: UserAuth,
) -> impl Responder {
    info!("Admin reprocess request for file_id: {}", file_id);

    // Get file record
    let pool_clone = pool.clone();
    let file_id_value = *file_id;
    let file_record = match web::block(move || {
        let mut conn = pool_clone.get()
            .map_err(|e| format!("Error getting DB connection: {e}"))?;
        files::table
            .find(file_id_value)
            .select(File::as_select())
            .first::<File>(&mut conn)
            .optional()
            .map_err(|e| format!("Error querying file: {e}"))
    })
    .await
    {
        Ok(Ok(Some(file))) => file,
        Ok(Ok(None)) => {
            info!("File not found: {}", file_id_value);
            return HttpResponse::NotFound().json(json!({
                "error": "File not found"
            }));
        }
        Ok(Err(e)) => {
            error!("Database error: {}", e);
            return HttpResponse::InternalServerError().json(json!({
                "error": "Database error"
            }));
        }
        Err(e) => {
            error!("Task error: {}", e);
            return HttpResponse::InternalServerError().json(json!({
                "error": "Internal error"
            }));
        }
    };

    // Check if user is admin or owner
    if !is_owner(&file_record, Some(auth.0)) {
        info!("User {} is not authorized to reprocess file {}", auth.0, file_id_value);
        return HttpResponse::Forbidden().json(json!({
            "error": "Not authorized"
        }));
    }

    // Check if file is an image
    let is_image = file_record.filename
        .to_lowercase()
        .ends_with(".jpg") || file_record.filename.to_lowercase().ends_with(".jpeg") ||
        file_record.filename.to_lowercase().ends_with(".png") ||
        file_record.filename.to_lowercase().ends_with(".gif") ||
        file_record.filename.to_lowercase().ends_with(".webp") ||
        file_record.filename.to_lowercase().ends_with(".bmp") ||
        file_record.filename.to_lowercase().ends_with(".tiff");

    if !is_image {
        info!("File {} is not an image, cannot reprocess", file_record.filename);
        return HttpResponse::BadRequest().json(json!({
            "error": "File is not an image"
        }));
    }

    // Submit job
    info!("Submitting reprocess job for file: {} (ID: {})", file_record.filename, file_record.id);
    job_processor.submit(Job::ProcessImage { file: file_record.clone() }).await;

    HttpResponse::Ok().json(json!({
        "message": "Image reprocessing job submitted",
        "file_id": file_id_value,
        "filename": file_record.filename
    }))
}
