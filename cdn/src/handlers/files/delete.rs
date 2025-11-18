use actix_web::{web, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::Error as DieselError;
use tracing::{error, instrument, warn};

use crate::auth::UserAuth;
use crate::cache::FileCache;
use crate::models::{File, FileLocation};
use crate::notification::{self, NotificationService};
use crate::schema::files;
use crate::types::config::AppConfig;

use super::is_owner;

#[instrument(skip(pool, config, auth, notification_service, cache))]
pub async fn delete_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    cache: web::Data<FileCache>,
    auth: UserAuth,
    notification_service: web::Data<NotificationService>,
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

    if !is_owner(&file_record, Some(auth.0)) {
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
    let locations: Vec<FileLocation> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .unwrap_or_else(|_| Ok(Vec::new()))
    .unwrap_or_default();

    let client = crate::http_client::get_client();
    for location in locations {
        let url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);
        let res = super::helpers::create_signed_request(
            client,
            reqwest::Method::DELETE,
            &url,
            Vec::new(), // DELETE has empty body
        )
        .send()
        .await;

        if let Err(e) = res {
            warn!("Failed to delete chunk from storage node {}: {}", location.storage_node_url, e);
        }
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let _ = web::block(move || {
        conn.transaction(|c| {
            diesel::delete(crate::schema::file_locations::table
                .filter(crate::schema::file_locations::file_checksum.eq(&checksum)))
                .execute(c)?;

            diesel::delete(files::table.find(file_id)).execute(c)
        })
    }).await;

    // Invalidate cache for this file
    cache.invalidate_file_completely(file_id, &file_record.checksum).await;

    let checksum = file_record.checksum.clone();
    tokio::spawn(async move {
        notification_service.publish(notification::Event::FileDeleted { checksum }).await;
    });

    HttpResponse::Ok().finish()
}
