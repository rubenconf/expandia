//! The user's saved advisor questions: list them, delete one or delete all.

use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

use crate::{auth::AuthUser, error::AppError, sources::history::Turn, AppState};

/// Most recent questions returned.
const HISTORY_LIMIT: usize = 150;

/// GET /api/history
pub async fn list(
    AuthUser(claims): AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<Turn>>, AppError> {
    Ok(Json(state.history.list(&claims.sub, HISTORY_LIMIT).await?))
}

/// DELETE /api/history/{at}: one saved question of the user.
pub async fn delete_one(
    AuthUser(claims): AuthUser,
    State(state): State<AppState>,
    Path(at): Path<i64>,
) -> Result<Json<Value>, AppError> {
    let removed = state.history.delete_one(&claims.sub, at).await?;
    Ok(Json(json!({ "removed": removed })))
}

/// DELETE /api/history: every saved question of the user.
pub async fn delete_all(
    AuthUser(claims): AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Value>, AppError> {
    let removed = state.history.delete_all(&claims.sub).await?;
    Ok(Json(json!({ "removed": removed })))
}
