//! Auth0 access token (JWT RS256) validation. Signing keys come from the tenant's JWKS and are
//! fetched again when an unknown `kid` shows up (key rotation), at most once a minute so forged
//! tokens cannot make every request call Auth0.

use axum::{extract::FromRequestParts, http::request::Parts};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use tokio::sync::{Mutex, RwLock};
use tokio::time::{Duration, Instant};

use crate::{error::AppError, AppState};

#[derive(Debug, Clone, Deserialize)]
pub struct Claims {
    /// Auth0 user id, e.g. "google-oauth2|1234".
    pub sub: String,
}

pub struct JwksCache {
    url: String,
    keys: RwLock<Option<JwkSet>>,
    last_fetch: Mutex<Option<Instant>>,
}

const REFETCH_EVERY: Duration = Duration::from_secs(60);

impl JwksCache {
    pub fn new(domain: &str) -> Self {
        Self {
            url: format!("https://{domain}/.well-known/jwks.json"),
            keys: RwLock::new(None),
            last_fetch: Mutex::new(None),
        }
    }

    async fn key_for(&self, kid: &str, http: &reqwest::Client) -> Result<DecodingKey, AppError> {
        if let Some(key) = self.lookup(kid).await {
            return Ok(key);
        }
        // Held during the download: concurrent requests wait for it instead of failing.
        let mut last = self.last_fetch.lock().await;
        if let Some(key) = self.lookup(kid).await {
            return Ok(key);
        }
        if last.is_some_and(|t| t.elapsed() < REFETCH_EVERY) {
            return Err(AppError::Unauthorized("unknown signing key".into()));
        }
        *last = Some(Instant::now());
        let set: JwkSet = http
            .get(&self.url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| AppError::Upstream(format!("JWKS: {e}")))?
            .json()
            .await
            .map_err(|e| AppError::Upstream(format!("JWKS: {e}")))?;
        *self.keys.write().await = Some(set);
        self.lookup(kid)
            .await
            .ok_or_else(|| AppError::Unauthorized("unknown signing key".into()))
    }

    async fn lookup(&self, kid: &str) -> Option<DecodingKey> {
        let keys = self.keys.read().await;
        DecodingKey::from_jwk(keys.as_ref()?.find(kid)?).ok()
    }
}

/// Signed-in user for handler tests, set as a request extension.
#[cfg(test)]
#[derive(Clone)]
pub struct TestUser(pub String);

/// Extractor that requires a valid Auth0 access token.
pub struct AuthUser(pub Claims);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        // Handler tests run as a fixed user; this branch does not exist outside `cargo test`.
        #[cfg(test)]
        if let Some(TestUser(sub)) = parts.extensions.get::<TestUser>() {
            return Ok(AuthUser(Claims { sub: sub.clone() }));
        }
        let token = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(|| AppError::Unauthorized("missing Authorization header".into()))?;

        let kid = decode_header(token)
            .map_err(|e| AppError::Unauthorized(e.to_string()))?
            .kid
            .ok_or_else(|| AppError::Unauthorized("token without kid".into()))?;
        let key = state.jwks.key_for(&kid, &state.http).await?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[&state.config.auth0_audience]);
        validation.set_issuer(&[format!("https://{}/", state.config.auth0_domain)]);

        let data = decode::<Claims>(token, &key, &validation)
            .map_err(|e| AppError::Unauthorized(e.to_string()))?;
        Ok(AuthUser(data.claims))
    }
}
