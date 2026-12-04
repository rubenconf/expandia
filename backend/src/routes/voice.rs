//! Voice: the advisor's answers read aloud and the chat bar microphone (ElevenLabs).

use axum::{
    body::Bytes,
    extract::State,
    http::{header, HeaderMap},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::AuthUser, error::AppError, AppState};

pub const MAX_AUDIO_BYTES: usize = 8 * 1024 * 1024;
/// Anything shorter is a click on the button, not speech.
const MIN_AUDIO_BYTES: usize = 1_000;
const MAX_TTS_CHARS: usize = 2_500;

#[derive(Deserialize)]
pub struct TtsRequest {
    text: String,
}

pub async fn tts(
    AuthUser(claims): AuthUser,
    State(state): State<AppState>,
    Json(req): Json<TtsRequest>,
) -> Result<impl IntoResponse, AppError> {
    state.paid_calls.check(&claims.sub)?;
    let text: String = req.text.trim().chars().take(MAX_TTS_CHARS).collect();
    if text.is_empty() {
        return Err(AppError::BadRequest("text cannot be empty".into()));
    }
    let audio = state.elevenlabs.speak(&text).await?;
    Ok(([(header::CONTENT_TYPE, "audio/mpeg")], audio))
}

/// The body is the raw clip recorded by the browser, with its `Content-Type`.
pub async fn stt(
    AuthUser(claims): AuthUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    audio: Bytes,
) -> Result<Json<Value>, AppError> {
    state.paid_calls.check(&claims.sub)?;
    if audio.len() < MIN_AUDIO_BYTES {
        return Err(AppError::BadRequest("the recording is too short".into()));
    }
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("audio/webm")
        .trim()
        .to_string();
    if !mime.starts_with("audio/") && mime != "video/webm" {
        return Err(AppError::BadRequest(format!(
            "unsupported audio type: {mime}"
        )));
    }
    let text = state.elevenlabs.transcribe(audio, &mime).await?;
    Ok(Json(json!({ "text": text })))
}
