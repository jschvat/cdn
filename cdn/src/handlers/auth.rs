use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::{DatabaseErrorKind, Error as DieselError};
use diesel::OptionalExtension;
use sha2::Digest;
use tracing::{error, info, warn};

use crate::auth::{self, UserAuth};
use crate::logging::{LogCategory, LogLevel};
use crate::models::{NewRefreshToken, NewUser, RefreshToken, User};
use crate::types::{AuthResponse, LoginRequest, RefreshRequest, RegisterRequest};

pub async fn register(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RegisterRequest>,
) -> impl Responder {
    let email = payload.email.trim().to_lowercase();
    crate::cdn_log_info!(LogCategory::Auth, "Register attempt: email={}", email);
    info!(email=%email, "register attempt");

    // Validate email
    if let Err(e) = auth::validate_email(&email) {
        crate::cdn_log_warn!(LogCategory::Auth, "Registration rejected - invalid email: {} - {}", email, e);
        warn!(email=%email, error=%e, "registration rejected: invalid email");
        return HttpResponse::BadRequest().body(e);
    }

    // Validate password
    if let Err(e) = auth::validate_password(&payload.password) {
        crate::cdn_log_warn!(LogCategory::Auth, "Registration rejected - invalid password for email: {}", email);
        warn!(email=%email, error=%e, "registration rejected: invalid password");
        return HttpResponse::BadRequest().body(e);
    }

    let hashed = match auth::hash_password(&payload.password) {
        Ok(h) => h,
        Err(e) => {
            error!(email=%email, error=%e, "registration failed while hashing password");
            return HttpResponse::InternalServerError().body(e);
        }
    };

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(email=%email, error=%e, "registration failed: unable to get DB connection");
            return HttpResponse::InternalServerError().body(e.to_string());
        }
    };

    let email_for_insert = email.clone();
    let hashed_for_insert = hashed.clone();
    let user_res = web::block(move || {
        diesel::insert_into(crate::schema::users::table)
            .values(NewUser { email: &email_for_insert, password_hash: &hashed_for_insert })
            .returning(User::as_returning())
            .get_result::<User>(&mut conn)
    })
    .await;

    let user = match user_res {
        Ok(Ok(user)) => user,
        Ok(Err(DieselError::DatabaseError(DatabaseErrorKind::UniqueViolation, _))) => {
            crate::cdn_log_warn!(LogCategory::Auth, "Registration failed - email already exists: {}", email);
            warn!(email=%email, "registration failed: email already exists");
            return HttpResponse::Conflict().body("Email already exists");
        }
        Ok(Err(err)) => {
            crate::cdn_log_error!(LogCategory::Auth, "Registration failed - database error for email {}: {}", email, err);
            error!(email=%email, error=%err, "registration failed: database error");
            return HttpResponse::InternalServerError().body("Failed to create user");
        }
        Err(err) => {
            crate::cdn_log_error!(LogCategory::Auth, "Registration failed - blocking error for email {}: {}", email, err);
            error!(email=%email, error=%err, "registration failed: blocking error");
            return HttpResponse::InternalServerError().body("Blocking error creating user");
        }
    };

    let (refresh_raw, _jti, exp) = match auth::mint_refresh(user.id) { Ok(v) => v, Err(e) => return HttpResponse::InternalServerError().body(e) };
    let (access, _access_jti, _access_exp) = match auth::mint_access(user.id) { Ok(t) => t, Err(e) => return HttpResponse::InternalServerError().body(e) };
    let token_hash = format!("{:x}", sha2::Sha256::digest(refresh_raw.as_bytes()));
    let user_agent = auth::extract_user_agent(&req);
    let token_hash_clone = token_hash.clone();
    let user_id_val = user.id;

    let mut conn2 = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(email=%email, error=%e, "Failed to get DB connection for refresh token storage");
            return HttpResponse::ServiceUnavailable()
                .body("Service temporarily unavailable - please try again");
        }
    };

    let _ = web::block(move || {
        diesel::insert_into(crate::schema::refresh_tokens::table)
            .values(NewRefreshToken {
                user_id: user_id_val,
                token_hash: &token_hash_clone,
                user_agent: user_agent.as_deref(),
                expires_at: exp
            })
            .execute(&mut conn2)
    }).await;

    crate::cdn_log_info!(LogCategory::Auth, "Registration successful: user_id={}, email={}", user.id, email);
    info!(user_id=user.id, email=%email, "registration successful");

    HttpResponse::Ok().json(AuthResponse { access_token: access, refresh_token: refresh_raw })
}

pub async fn login(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<LoginRequest>,
) -> impl Responder {
    let email = payload.email.trim().to_lowercase();
    crate::cdn_log_info!(LogCategory::Auth, "Login attempt: email={}", email);
    info!(email=%email, "login attempt");

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(email=%email, error=%e, "login failed: unable to get DB connection");
            return HttpResponse::InternalServerError().body(e.to_string());
        }
    };
    let email_for_lookup = email.clone();
    let user_res = web::block(move || {
        crate::schema::users::table
            .filter(crate::schema::users::email.eq(&email_for_lookup))
            .select(User::as_select())
            .first::<User>(&mut conn)
    })
    .await;

    let user = match user_res {
        Ok(Ok(user)) => user,
        Ok(Err(DieselError::NotFound)) => {
            crate::cdn_log_warn!(LogCategory::Auth, "Login failed - user not found: email={}", email);
            warn!(email=%email, "login failed: user not found");
            return HttpResponse::Unauthorized().body("Invalid credentials");
        }
        Ok(Err(err)) => {
            crate::cdn_log_error!(LogCategory::Auth, "Login failed - database error for email {}: {}", email, err);
            error!(email=%email, error=%err, "login failed: database error");
            return HttpResponse::InternalServerError().body("Failed to load user");
        }
        Err(err) => {
            crate::cdn_log_error!(LogCategory::Auth, "Login failed - blocking error for email {}: {}", email, err);
            error!(email=%email, error=%err, "login failed: blocking error");
            return HttpResponse::InternalServerError().body("Blocking error loading user");
        }
    };

    if !auth::verify_password(&payload.password, &user.password_hash) {
        crate::cdn_log_warn!(LogCategory::Auth, "Login failed - invalid password: user_id={}, email={}", user.id, email);
        warn!(email=%email, user_id=user.id, "login failed: invalid password");
        return HttpResponse::Unauthorized().body("Invalid credentials");
    }

    let (access, _access_jti, _access_exp) = match auth::mint_access(user.id) {
        Ok(t) => t,
        Err(e) => {
            error!(user_id=user.id, email=%email, error=%e, "login failed: unable to mint access token");
            return HttpResponse::InternalServerError().body(e);
        }
    };
    let (refresh_raw, _jti, exp) = match auth::mint_refresh(user.id) {
        Ok(v) => v,
        Err(e) => {
            error!(user_id=user.id, email=%email, error=%e, "login failed: unable to mint refresh token");
            return HttpResponse::InternalServerError().body(e);
        }
    };
    let token_hash = format!("{:x}", sha2::Sha256::digest(refresh_raw.as_bytes()));
    let user_agent = auth::extract_user_agent(&req);
    let token_hash_clone = token_hash.clone();
    let user_id_val = user.id;

    let mut conn2 = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(user_id=user.id, email=%email, error=%e, "Failed to get DB connection for refresh token storage");
            return HttpResponse::ServiceUnavailable()
                .body("Service temporarily unavailable - please try again");
        }
    };

    let _ = web::block(move || {
        diesel::insert_into(crate::schema::refresh_tokens::table)
            .values(NewRefreshToken {
                user_id: user_id_val,
                token_hash: &token_hash_clone,
                user_agent: user_agent.as_deref(),
                expires_at: exp
            })
            .execute(&mut conn2)
    }).await;

    crate::cdn_log_info!(LogCategory::Auth, "Login successful: user_id={}, email={}", user.id, email);
    info!(user_id=user.id, email=%email, "login successful");

    HttpResponse::Ok().json(AuthResponse { access_token: access, refresh_token: refresh_raw })
}

pub async fn refresh_token(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RefreshRequest>,
) -> impl Responder {
    let claims = match auth::verify_refresh(&payload.refresh_token) { Ok(c) => c, Err(_) => return HttpResponse::Unauthorized().finish() };
    let token_hash = format!("{:x}", sha2::Sha256::digest(payload.refresh_token.as_bytes()));
    let mut conn = match pool.get() { Ok(c) => c, Err(e) => return HttpResponse::InternalServerError().body(e.to_string()) };
    let found = web::block(move || {
        crate::schema::refresh_tokens::table
            .filter(crate::schema::refresh_tokens::user_id.eq(claims.sub))
            .filter(crate::schema::refresh_tokens::token_hash.eq(&token_hash))
            .filter(crate::schema::refresh_tokens::revoked_at.is_null())
            .select(RefreshToken::as_select())
            .first::<RefreshToken>(&mut conn)
            .optional()
    }).await;
    let Ok(Ok(Some(existing))) = found else { return HttpResponse::Unauthorized().finish() };
    if existing.expires_at < chrono::Utc::now() { return HttpResponse::Unauthorized().finish(); }

    // rotate: revoke old and insert new
    let (new_refresh_raw, _jti, exp) = match auth::mint_refresh(claims.sub) { Ok(v) => v, Err(e) => return HttpResponse::InternalServerError().body(e) };
    let new_hash = format!("{:x}", sha2::Sha256::digest(new_refresh_raw.as_bytes()));
    let user_agent = auth::extract_user_agent(&req);
    let new_hash_clone = new_hash.clone();
    let user_id_val = claims.sub;
    let existing_id = existing.id;

    let mut conn2 = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(user_id=claims.sub, error=%e, "Failed to get DB connection for token rotation");
            return HttpResponse::ServiceUnavailable()
                .body("Service temporarily unavailable - please try again");
        }
    };

    let _ = web::block(move || {
        let _ = diesel::update(crate::schema::refresh_tokens::table.find(existing_id))
            .set(crate::schema::refresh_tokens::revoked_at.eq(chrono::Utc::now()))
            .execute(&mut conn2)?;
        diesel::insert_into(crate::schema::refresh_tokens::table)
            .values(NewRefreshToken {
                user_id: user_id_val,
                token_hash: &new_hash_clone,
                user_agent: user_agent.as_deref(),
                expires_at: exp
            })
            .execute(&mut conn2)
    }).await;
    let (access, _access_jti, _access_exp) = match auth::mint_access(claims.sub) {
        Ok(t) => t,
        Err(e) => {
            error!(user_id=claims.sub, error=%e, "refresh failed: unable to mint access token");
            return HttpResponse::InternalServerError().body("Failed to mint access token");
        }
    };
    HttpResponse::Ok().json(AuthResponse { access_token: access, refresh_token: new_refresh_raw })
}

pub async fn logout(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RefreshRequest>,
) -> impl Responder {
    // Revoke refresh token in database
    let token_hash = format!("{:x}", sha2::Sha256::digest(payload.refresh_token.as_bytes()));
    let mut conn = match pool.get() { Ok(c) => c, Err(e) => return HttpResponse::InternalServerError().body(e.to_string()) };
    let _ = web::block(move || {
        diesel::update(crate::schema::refresh_tokens::table)
            .filter(crate::schema::refresh_tokens::token_hash.eq(&token_hash))
            .filter(crate::schema::refresh_tokens::revoked_at.is_null())
            .set(crate::schema::refresh_tokens::revoked_at.eq(chrono::Utc::now()))
            .execute(&mut conn)
    }).await;

    // Blacklist refresh token JTI
    if let Ok(refresh_claims) = auth::verify_refresh(&payload.refresh_token) {
        let exp = chrono::DateTime::from_timestamp(refresh_claims.exp as i64, 0)
            .unwrap_or_else(|| chrono::Utc::now() + chrono::Duration::days(30));

        if let Err(e) = auth::blacklist_token(
            &pool,
            refresh_claims.jti,
            refresh_claims.sub,
            "refresh",
            exp,
            Some("User logout".to_string()),
        ) {
            warn!("Failed to blacklist refresh token: {}", e);
        }
    }

    // Blacklist access token JTI if provided
    if let Some(auth_header) = req.headers().get(actix_web::http::header::AUTHORIZATION) {
        if let Ok(auth_str) = auth_header.to_str() {
            if let Some(token) = auth_str.strip_prefix("Bearer ") {
                if let Ok(access_claims) = auth::verify_access(token) {
                    let exp = chrono::DateTime::from_timestamp(access_claims.exp as i64, 0)
                        .unwrap_or_else(|| chrono::Utc::now() + chrono::Duration::minutes(15));

                    if let Err(e) = auth::blacklist_token(
                        &pool,
                        access_claims.jti,
                        access_claims.sub,
                        "access",
                        exp,
                        Some("User logout".to_string()),
                    ) {
                        warn!("Failed to blacklist access token: {}", e);
                    }
                }
            }
        }
    }

    HttpResponse::Ok().finish()
}

pub async fn me(_auth: UserAuth, pool: web::Data<Pool<ConnectionManager<PgConnection>>>) -> impl Responder {
    let user_id = _auth.0;
    let mut conn = match pool.get() { Ok(c) => c, Err(e) => return HttpResponse::InternalServerError().body(e.to_string()) };
    let res = web::block(move || {
        crate::schema::users::table
            .find(user_id)
            .select(User::as_select())
            .first::<User>(&mut conn)
    }).await;
    match res {
        Ok(Ok(user)) => HttpResponse::Ok().json(serde_json::json!({"id": user.id, "email": user.email, "created_at": user.created_at})),
        _ => HttpResponse::NotFound().finish(),
    }
}
