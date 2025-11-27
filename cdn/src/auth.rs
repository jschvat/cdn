use std::{env};
use base64::Engine;

use actix_web::{dev::Payload, Error as ActixError, FromRequest, HttpRequest};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use chrono::{Utc, Duration as ChronoDuration};

use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, Algorithm};
use once_cell::sync::Lazy;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};



// Input validation
pub fn validate_email(email: &str) -> Result<(), String> {
    let email = email.trim();
    if email.is_empty() {
        return Err("Email cannot be empty".to_string());
    }
    if email.len() > 255 {
        return Err("Email too long".to_string());
    }
    // Basic email regex
    let email_regex = regex::Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$")
        .map_err(|e| e.to_string())?;
    if !email_regex.is_match(email) {
        return Err("Invalid email format".to_string());
    }
    Ok(())
}

pub fn validate_password(password: &str) -> Result<(), String> {
    if password.len() < 12 {
        return Err("Password must be at least 12 characters".to_string());
    }
    if password.len() > 128 {
        return Err("Password too long".to_string());
    }
    // Check for at least one lowercase, one uppercase, one number, and one special character
    let has_lowercase = password.chars().any(|c| c.is_lowercase());
    let has_uppercase = password.chars().any(|c| c.is_uppercase());
    let has_number = password.chars().any(|c| c.is_numeric());
    let has_special = password.chars().any(|c| !c.is_alphanumeric());

    if !has_lowercase {
        return Err("Password must contain at least one lowercase letter".to_string());
    }
    if !has_uppercase {
        return Err("Password must contain at least one uppercase letter".to_string());
    }
    if !has_number {
        return Err("Password must contain at least one number".to_string());
    }
    if !has_special {
        return Err("Password must contain at least one special character".to_string());
    }
    Ok(())
}

static ACCESS_SECRET: Lazy<String> = Lazy::new(|| {
    env::var("JWT_ACCESS_SECRET").expect("JWT_ACCESS_SECRET must be set in environment")
});
static REFRESH_SECRET: Lazy<String> = Lazy::new(|| {
    env::var("JWT_REFRESH_SECRET").expect("JWT_REFRESH_SECRET must be set in environment")
});
static PEPPER: Lazy<String> = Lazy::new(|| env::var("ARGON2_PEPPER").unwrap_or_default());

pub fn hash_password(password: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let salt_b64 = base64::engine::general_purpose::STANDARD.encode(salt);
    let argon = Argon2::default();
    let data = format!("{}{}", password, PEPPER.as_str());
    let hash = argon2::password_hash::SaltString::encode_b64(salt.as_slice()).map_err(|e| e.to_string())?;
    let ph = argon
        .hash_password(data.as_bytes(), &hash)
        .map_err(|e| e.to_string())?
        .to_string();
    Ok(format!("{}:{}", salt_b64, ph))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let mut parts = stored.splitn(2, ':');
    let salt_b64 = match parts.next() { Some(s) => s, None => return false };
    let ph_str = match parts.next() { Some(s) => s, None => return false };
    let Ok(_salt) = base64::engine::general_purpose::STANDARD.decode(salt_b64) else { return false };
    let data = format!("{}{}", password, PEPPER.as_str());
    let argon = Argon2::default();
    let Ok(parsed) = PasswordHash::new(ph_str) else { return false };
    argon.verify_password(data.as_bytes(), &parsed).is_ok()
}

#[derive(Serialize, Deserialize)]
pub struct Claims { pub sub: i32, pub jti: String, pub exp: usize, pub iat: usize }

fn ttl_minutes() -> i64 { env::var("ACCESS_TOKEN_TTL_MIN").ok().and_then(|v| v.parse().ok()).unwrap_or(20160) } // 2 weeks default
fn refresh_ttl_days() -> i64 { env::var("REFRESH_TOKEN_TTL_DAYS").ok().and_then(|v| v.parse().ok()).unwrap_or(30) }

pub fn mint_access(user_id: i32) -> Result<(String, String, chrono::DateTime<Utc>), String> {
    let now = Utc::now();
    let exp = now + ChronoDuration::minutes(ttl_minutes());
    let mut rand_bytes = [0u8; 16];
    OsRng.fill_bytes(&mut rand_bytes);
    let jti = hex::encode(rand_bytes);
    let claims = Claims { sub: user_id, jti: jti.clone(), iat: now.timestamp() as usize, exp: exp.timestamp() as usize };
    let token = jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &EncodingKey::from_secret(ACCESS_SECRET.as_bytes())).map_err(|e| e.to_string())?;
    Ok((token, jti, exp))
}

pub fn verify_access(token: &str) -> Result<Claims, String> {
    let data = jsonwebtoken::decode::<Claims>(token, &DecodingKey::from_secret(ACCESS_SECRET.as_bytes()), &Validation::new(Algorithm::HS256)).map_err(|e| e.to_string())?;
    Ok(data.claims)
}

/// Verify access token and check blacklist
pub fn verify_access_with_blacklist(
    token: &str,
    pool: &Pool<ConnectionManager<PgConnection>>,
) -> Result<Claims, String> {
    let claims = verify_access(token)?;

    // Check if token is blacklisted
    if is_token_blacklisted(pool, &claims.jti)? {
        return Err("Token has been revoked".to_string());
    }

    Ok(claims)
}

#[derive(Serialize, Deserialize)]
pub struct RefreshClaims { pub sub: i32, pub jti: String, pub exp: usize, pub iat: usize }

pub fn mint_refresh(user_id: i32) -> Result<(String, String, chrono::DateTime<Utc>), String> {
    let now = Utc::now();
    let exp = now + ChronoDuration::days(refresh_ttl_days());
    let mut rand_bytes = [0u8; 16];
    OsRng.fill_bytes(&mut rand_bytes);
    let jti = hex::encode(rand_bytes);
    let claims = RefreshClaims { sub: user_id, jti: jti.clone(), iat: now.timestamp() as usize, exp: exp.timestamp() as usize };
    let token = jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &EncodingKey::from_secret(REFRESH_SECRET.as_bytes())).map_err(|e| e.to_string())?;
    Ok((token, jti, exp))
}

pub fn verify_refresh(token: &str) -> Result<RefreshClaims, String> {
    let data = jsonwebtoken::decode::<RefreshClaims>(token, &DecodingKey::from_secret(REFRESH_SECRET.as_bytes()), &Validation::new(Algorithm::HS256)).map_err(|e| e.to_string())?;
    Ok(data.claims)
}

pub fn extract_user_agent(req: &HttpRequest) -> Option<String> {
    req.headers()
        .get(actix_web::http::header::USER_AGENT)
        .and_then(|hv| hv.to_str().ok())
        .map(|s| s.to_string())
}

// Request extractor to access current user id
#[derive(Debug)]
pub struct UserAuth(pub i32);

impl FromRequest for UserAuth {
    type Error = ActixError;
    type Future = std::future::Ready<Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let unauthorized = || actix_web::error::ErrorUnauthorized("Missing or invalid token");
        let result = req
            .headers()
            .get(actix_web::http::header::AUTHORIZATION)
            .and_then(|hv| hv.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .ok_or_else(unauthorized)
            .and_then(|t| verify_access(t).map_err(|_| unauthorized()))
            .map(|c| UserAuth(c.sub));
        std::future::ready(result)
    }
}

// Token blacklist functions
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use crate::models::{TokenBlacklist, NewTokenBlacklist};
use crate::schema::token_blacklist;

/// Check if a token JTI is blacklisted
pub fn is_token_blacklisted(
    pool: &Pool<ConnectionManager<PgConnection>>,
    jti: &str,
) -> Result<bool, String> {
    let mut conn = pool.get()
        .map_err(|e| format!("Failed to get DB connection: {}", e))?;

    let result = token_blacklist::table
        .filter(token_blacklist::jti.eq(jti))
        .select(TokenBlacklist::as_select())
        .first::<TokenBlacklist>(&mut conn)
        .optional()
        .map_err(|e| format!("Database error: {}", e))?;

    Ok(result.is_some())
}

/// Add a token to the blacklist
pub fn blacklist_token(
    pool: &Pool<ConnectionManager<PgConnection>>,
    jti: String,
    user_id: i32,
    token_type: &str,
    expires_at: chrono::DateTime<Utc>,
    reason: Option<String>,
) -> Result<(), String> {
    let mut conn = pool.get()
        .map_err(|e| format!("Failed to get DB connection: {}", e))?;

    let new_blacklist_entry = NewTokenBlacklist {
        jti,
        user_id,
        token_type: token_type.to_string(),
        expires_at: expires_at.naive_utc(),
        reason,
    };

    diesel::insert_into(token_blacklist::table)
        .values(&new_blacklist_entry)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to blacklist token: {}", e))?;

    Ok(())
}

/// Clean up expired blacklist entries (should be run periodically)
pub fn cleanup_expired_blacklist(
    pool: &Pool<ConnectionManager<PgConnection>>,
) -> Result<usize, String> {
    let mut conn = pool.get()
        .map_err(|e| format!("Failed to get DB connection: {}", e))?;

    let now = Utc::now().naive_utc();
    let deleted = diesel::delete(
        token_blacklist::table.filter(token_blacklist::expires_at.lt(now))
    )
    .execute(&mut conn)
    .map_err(|e| format!("Failed to cleanup blacklist: {}", e))?;

    Ok(deleted)
}
