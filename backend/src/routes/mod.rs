pub mod advisor;
pub mod expansion;
mod history;
mod prompts;
pub mod regions;
mod search;
mod status;
pub mod tiles;
mod voice;

use axum::{
    extract::DefaultBodyLimit,
    routing::{delete, get, post},
    Json, Router,
};
use serde_json::{json, Value};

use crate::AppState;

/// Every route except `/api/health` requires an Auth0 access token (`AuthUser`).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/status", get(status::status))
        .route("/api/sectors", get(expansion::sectors))
        .route("/api/places", get(expansion::places))
        .route("/api/viability/grid", post(expansion::grid))
        .route("/api/viability/point", post(expansion::point))
        .route("/api/regions/geometry", get(regions::geometry))
        .route("/api/regions", get(regions::competitors))
        .route("/api/tiles/flood/{period}/{z}/{x}/{y}", get(tiles::flood))
        .route("/api/advisor", post(advisor::ask))
        .route(
            "/api/history",
            get(history::list).delete(history::delete_all),
        )
        .route("/api/history/{at}", delete(history::delete_one))
        .route("/api/tts", post(voice::tts))
        .route(
            "/api/stt",
            post(voice::stt).layer(DefaultBodyLimit::max(voice::MAX_AUDIO_BYTES)),
        )
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}
