use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::Error as DieselError;
use tracing::{error, instrument, warn};

use crate::auth::UserAuth;
use crate::models::{File, FileLocation};
use crate::schema::files;
use crate::types::config::AppConfig;

use super::{can_read_file, auth_user_id};

#[instrument(skip(pool, config, req))]
pub async fn internal_get_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    req: HttpRequest,
) -> impl Responder {
    // Authenticate the request from the edge server
    let admin_token = match config.admin_token() {
        Some(token) => token,
        None => {
            error!("internal_get_file: ADMIN_TOKEN is not set on the origin server.");
            return HttpResponse::InternalServerError().finish();
        }
    };

    let auth_header = req.headers().get("Authorization").and_then(|h| h.to_str().ok());
    if auth_header != Some(&format!("Bearer {}", admin_token)) {
        warn!("internal_get_file: Invalid or missing token from edge server.");
        return HttpResponse::Unauthorized().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("internal_get_file: Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    // Get storage locations for this file
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("internal_get_file: Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    let locations = match locations {
        Ok(locs) if !locs.is_empty() => locs,
        _ => {
            error!("internal_get_file: No storage locations found for file checksum: {}", file_record.checksum);
            return HttpResponse::NotFound().body("File not found on any storage node");
        }
    };

    // Fetch from a random storage node and stream to client
    let location = locations.get(rand::random::<usize>() % locations.len()).unwrap();
    let storage_url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);

    let client = reqwest::Client::new();
    match client.get(&storage_url).send().await {
        Ok(response) if response.status().is_success() => {
            let mut http_response = HttpResponse::Ok();

            // Forward content-type if available
            if let Some(content_type) = response.headers().get("content-type") {
                http_response.insert_header(("content-type", content_type.clone()));
            }

            // Convert reqwest response to actix-web body
            use futures_util::TryStreamExt;
            let stream = response.bytes_stream().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, e)
            });
            http_response.streaming(stream)
        }
        Ok(response) => {
            error!("internal_get_file: Storage node returned status {}", response.status());
            HttpResponse::BadGateway().body("Failed to fetch from storage node")
        }
        Err(e) => {
            error!("internal_get_file: Failed to contact storage node: {}", e);
            HttpResponse::BadGateway().body("Failed to contact storage node")
        }
    }
}


#[instrument(skip(pool, auth))]
pub async fn download_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    auth: Option<UserAuth>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    let user_id = auth.map(|u| u.0);
    if !can_read_file(&file_record, user_id) {
        return HttpResponse::Forbidden().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    match locations {
        Ok(locs) if !locs.is_empty() => {
            let location = locs.get(rand::random::<usize>() % locs.len()).unwrap();
            let redirect_url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);
            HttpResponse::Found()
                .append_header(("Location", redirect_url))
                .finish()
        }
        _ => {
            error!("No storage locations found for file checksum: {}", file_record.checksum);
            HttpResponse::NotFound().body("File not found on any storage node")
        }
    }
}
