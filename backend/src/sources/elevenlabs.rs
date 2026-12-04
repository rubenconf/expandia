//! ElevenLabs text to speech and speech to text (Scribe).

use axum::body::Bytes;
use serde_json::{json, Value};

use super::health::{reason, Health};
use crate::error::AppError;

const API: &str = "https://api.elevenlabs.io/v1";
const TTS_MODEL: &str = "eleven_multilingual_v2";
const STT_MODEL: &str = "scribe_v1";

pub struct ElevenLabsClient {
    http: reqwest::Client,
    api_key: Option<String>,
    voice_id: String,
    pub health: Health,
}

impl ElevenLabsClient {
    pub fn new(http: reqwest::Client, api_key: Option<String>, voice_id: String) -> Self {
        Self {
            http,
            api_key,
            voice_id,
            health: Health::default(),
        }
    }

    pub fn configured(&self) -> bool {
        self.api_key.is_some()
    }

    /// Checks the key (free call). A key without the `user_read` permission is not an error.
    pub async fn check_key(&self) {
        let Some(key) = &self.api_key else { return };
        let Ok(resp) = self
            .http
            .get(format!("{API}/user"))
            .header("xi-api-key", key)
            .send()
            .await
        else {
            self.health.fail("Unreachable");
            return;
        };
        let code = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if code == 200 {
            self.health.ok();
        } else if body["detail"]["status"] == "invalid_api_key" {
            tracing::error!("ElevenLabs rejected ELEVENLABS_API_KEY");
            self.health.fail(reason(401));
        }
    }

    fn key(&self) -> Result<&str, AppError> {
        self.api_key
            .as_deref()
            .ok_or_else(|| AppError::Unavailable("ELEVENLABS_API_KEY is not set".into()))
    }

    /// MP3 audio of `text`.
    pub async fn speak(&self, text: &str) -> Result<Bytes, AppError> {
        let resp = self
            .http
            .post(format!(
                "{API}/text-to-speech/{}?output_format=mp3_44100_128",
                self.voice_id
            ))
            .header("xi-api-key", self.key()?)
            .json(&json!({ "text": text, "model_id": TTS_MODEL }))
            .send()
            .await
            .map_err(|e| self.upstream(e))?;
        self.check(&resp)?;
        resp.bytes().await.map_err(|e| self.upstream(e))
    }

    /// Transcribes a short clip; the language is detected automatically.
    pub async fn transcribe(&self, audio: Bytes, mime: &str) -> Result<String, AppError> {
        let ext = match mime {
            m if m.contains("mp4") => "m4a",
            m if m.contains("ogg") => "ogg",
            _ => "webm",
        };
        let file = reqwest::multipart::Part::bytes(audio.to_vec())
            .file_name(format!("speech.{ext}"))
            .mime_str(mime)
            .map_err(|e| AppError::BadRequest(format!("audio type: {e}")))?;
        let form = reqwest::multipart::Form::new()
            .text("model_id", STT_MODEL)
            .text("tag_audio_events", "false")
            .part("file", file);
        let resp = self
            .http
            .post(format!("{API}/speech-to-text"))
            .header("xi-api-key", self.key()?)
            .multipart(form)
            .send()
            .await
            .map_err(|e| self.upstream(e))?;
        self.check(&resp)?;
        let body: Value = resp.json().await.map_err(|e| self.upstream(e))?;
        Ok(body["text"].as_str().unwrap_or("").trim().to_string())
    }
}

impl ElevenLabsClient {
    fn check(&self, resp: &reqwest::Response) -> Result<(), AppError> {
        let status = resp.status();
        if status.is_success() {
            self.health.ok();
            Ok(())
        } else {
            self.health.fail(reason(status.as_u16()));
            Err(AppError::Upstream(format!("ElevenLabs {status}")))
        }
    }

    fn upstream(&self, e: reqwest::Error) -> AppError {
        self.health.fail(if e.is_timeout() {
            "Timed out"
        } else {
            "Unreachable"
        });
        AppError::Upstream(format!("ElevenLabs: {e}"))
    }
}
