use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub frontend_origin: String,
    pub auth0_domain: String,
    pub auth0_audience: String,
    pub gemini_api_key: Option<String>,
    /// Main model first, then the ones tried when it is rate-limited or unavailable.
    pub gemini_models: Vec<String>,
    pub locatan_api_key: Option<String>,
    pub elevenlabs_api_key: Option<String>,
    pub elevenlabs_voice_id: String,
    pub database_url: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let mut gemini_models =
            vec![var("GEMINI_MODEL").unwrap_or_else(|| "gemini-3.8-flash".into())];
        let fallbacks = var("GEMINI_FALLBACK_MODELS").unwrap_or_else(|| {
            "gemini-3.6-flash,gemini-3.5-flash,gemini-3.1-flash-lite,gemini-flash-lite-latest"
                .into()
        });
        for model in fallbacks.split(',').map(str::trim) {
            if !model.is_empty() && !gemini_models.iter().any(|m| m == model) {
                gemini_models.push(model.to_string());
            }
        }

        let required =
            |key: &str| var(key).unwrap_or_else(|| panic!("missing environment variable {key}"));
        Self {
            port: var("PORT").and_then(|p| p.parse().ok()).unwrap_or(8080),
            frontend_origin: var("FRONTEND_ORIGIN")
                .unwrap_or_else(|| "http://localhost:5173".into()),
            auth0_domain: required("AUTH0_DOMAIN"),
            auth0_audience: required("AUTH0_AUDIENCE"),
            gemini_api_key: var("GEMINI_API_KEY"),
            gemini_models,
            locatan_api_key: var("LOCATAN_API_KEY"),
            elevenlabs_api_key: var("ELEVENLABS_API_KEY"),
            elevenlabs_voice_id: var("ELEVENLABS_VOICE_ID")
                .unwrap_or_else(|| "EXAVITQu4vr4xnSDxMaL".into()),
            database_url: var("DATABASE_URL"),
        }
    }
}

/// A non-empty environment variable.
pub fn var(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}
