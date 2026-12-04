//! Gemini REST client (generateContent with structured JSON output). When a model is
//! rate-limited (429), overloaded (5xx), slow or gone (404), the next configured model is tried,
//! and the failed one is skipped for a while.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::health::{reason, Health};
use crate::error::AppError;

const API: &str = "https://generativelanguage.googleapis.com/v1beta/models";
/// Longest wait for one model before trying the next.
const MODEL_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a model that failed is skipped.
const COOLDOWN: Duration = Duration::from_secs(120);

pub struct GeminiClient {
    http: reqwest::Client,
    api_key: Option<String>,
    models: Vec<String>,
    /// Models that failed recently, and when they may be tried again.
    cooling: Mutex<HashMap<String, Instant>>,
    pub health: Health,
}

impl GeminiClient {
    pub fn new(http: reqwest::Client, api_key: Option<String>, models: Vec<String>) -> Self {
        Self {
            http,
            api_key,
            models,
            cooling: Mutex::new(HashMap::new()),
            health: Health::default(),
        }
    }

    pub fn configured(&self) -> bool {
        self.api_key.is_some()
    }

    /// Checks the key without using generation quota.
    pub async fn check_key(&self) {
        let Some(api_key) = &self.api_key else { return };
        let resp = self
            .http
            .get(format!("{API}?pageSize=1"))
            .header("x-goog-api-key", api_key)
            .timeout(MODEL_TIMEOUT)
            .send()
            .await;
        match resp.map(|r| r.status().as_u16()) {
            Ok(200) => self.health.ok(),
            Ok(code @ (400 | 401 | 403)) => {
                tracing::error!("Gemini rejected GEMINI_API_KEY ({code})");
                self.health.fail(reason(code));
            }
            Ok(_) => {}
            Err(_) => self.health.fail("Unreachable"),
        }
    }

    /// Asks for a JSON answer that follows `schema`.
    pub async fn json(&self, system: &str, prompt: &str, schema: Value) -> Result<Value, AppError> {
        let Some(api_key) = &self.api_key else {
            return Err(AppError::Unavailable("GEMINI_API_KEY is not set".into()));
        };
        let body = json!({
            "systemInstruction": { "parts": [{ "text": system }] },
            "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
            "generationConfig": { "responseMimeType": "application/json", "responseSchema": schema },
        });
        let mut last_error = AppError::Upstream("Gemini: no model configured".into());
        for model in self.order() {
            match self.generate(api_key, &model, &body).await {
                Ok(text) => {
                    self.health.ok();
                    return serde_json::from_str(text.trim()).map_err(|e| {
                        AppError::Upstream(format!("Gemini returned invalid JSON: {e}"))
                    });
                }
                Err((retryable, e)) => {
                    tracing::warn!("Gemini model {model} failed: {e}");
                    last_error = e;
                    if let Ok(mut cooling) = self.cooling.lock() {
                        cooling.insert(model, Instant::now() + COOLDOWN);
                    }
                    if !retryable {
                        break;
                    }
                }
            }
        }
        Err(last_error)
    }

    /// Configured models, those that failed recently last.
    fn order(&self) -> Vec<String> {
        let now = Instant::now();
        let cooling = self.cooling.lock().map(|c| c.clone()).unwrap_or_default();
        let (ready, cold): (Vec<_>, Vec<_>) = self
            .models
            .iter()
            .cloned()
            .partition(|m| cooling.get(m).is_none_or(|until| *until <= now));
        ready.into_iter().chain(cold).collect()
    }

    /// One attempt with `model`. The error says whether another model may succeed.
    async fn generate(
        &self,
        api_key: &str,
        model: &str,
        body: &Value,
    ) -> Result<String, (bool, AppError)> {
        let resp = self
            .http
            .post(format!("{API}/{model}:generateContent"))
            .header("x-goog-api-key", api_key)
            .timeout(MODEL_TIMEOUT)
            .json(body)
            .send()
            .await
            .map_err(|e| {
                self.health.fail(if e.is_timeout() {
                    "Timed out"
                } else {
                    "Unreachable"
                });
                (true, AppError::Upstream(format!("Gemini: {e}")))
            })?;

        let status = resp.status();
        if !status.is_success() {
            let retryable = matches!(status.as_u16(), 404 | 429) || status.is_server_error();
            let body: Value = resp.json().await.unwrap_or(Value::Null);
            let detail = body["error"]["message"].as_str().unwrap_or("");
            let key_rejected = matches!(status.as_u16(), 401 | 403)
                || (status.as_u16() == 400 && detail.contains("API key"));
            self.health.fail(if key_rejected {
                reason(401)
            } else {
                reason(status.as_u16())
            });
            let message = match status.as_u16() {
                _ if key_rejected => "GEMINI_API_KEY was rejected".to_string(),
                _ => body["error"]["message"]
                    .as_str()
                    .unwrap_or("no details")
                    .chars()
                    .take(160)
                    .collect(),
            };
            tracing::warn!("Gemini {status} ({model}): {message}");
            return Err((
                retryable,
                AppError::Upstream(format!("Gemini {status}: {message}")),
            ));
        }

        let value: Value = resp
            .json()
            .await
            .map_err(|e| (true, AppError::Upstream(format!("Gemini: {e}"))))?;
        let text: String = value["candidates"][0]["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["text"].as_str())
            .collect();
        if text.is_empty() {
            return Err((true, AppError::Upstream("Gemini returned no text".into())));
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_models_are_tried_last() {
        let models = ["a", "b", "c"].map(String::from).to_vec();
        let gemini = GeminiClient::new(reqwest::Client::new(), None, models);
        assert_eq!(gemini.order(), ["a", "b", "c"]);
        let later = Instant::now() + COOLDOWN;
        gemini.cooling.lock().unwrap().insert("a".into(), later);
        assert_eq!(gemini.order(), ["b", "c", "a"]);
        // Once the cooldown is over, the configured order is back.
        gemini
            .cooling
            .lock()
            .unwrap()
            .insert("a".into(), Instant::now());
        assert_eq!(gemini.order(), ["a", "b", "c"]);
    }
}
