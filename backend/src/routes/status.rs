//! GET /api/status: which external services work, so the UI can tell the user why a feature fails.

use axum::{extract::State, Json};
use serde::Serialize;

use crate::{auth::AuthUser, sources::health::ServiceStatus, AppState};

#[derive(Serialize)]
pub struct Status {
    services: Vec<ServiceStatus>,
}

pub async fn status(_user: AuthUser, State(state): State<AppState>) -> Json<Status> {
    Json(Status {
        services: vec![
            state
                .gemini
                .health
                .status("gemini", "Gemini", "AI advisor", state.gemini.configured()),
            state.elevenlabs.health.status(
                "elevenlabs",
                "ElevenLabs",
                "Voice input and output",
                state.elevenlabs.configured(),
            ),
            state.history.health.status(
                "database",
                "Tiger Data",
                "Saved questions",
                state.history.configured(),
            ),
            state.locatan.health.status(
                "locatan",
                "Locatan",
                "Socioeconomic data for new areas",
                state.locatan.configured(),
            ),
        ],
    })
}
