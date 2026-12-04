mod auth;
mod config;
mod domain;
mod error;
mod rate_limit;
mod routes;
mod sources;

use std::{path::PathBuf, sync::Arc, time::Duration};

use axum::http::{header, HeaderValue, Method};
use tower_http::{compression::CompressionLayer, cors::CorsLayer, trace::TraceLayer};
use tracing_subscriber::EnvFilter;

use crate::{
    auth::JwksCache,
    config::Config,
    domain::footfall::FootfallIndex,
    rate_limit::RateLimiter,
    routes::{regions::RegionStore, tiles::TileCache},
    sources::elevenlabs::ElevenLabsClient,
    sources::gemini::GeminiClient,
    sources::history::HistoryStore,
    sources::locatan::LocatanClient,
    sources::places::PlaceIndex,
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub http: reqwest::Client,
    pub jwks: Arc<JwksCache>,
    pub gemini: Arc<GeminiClient>,
    pub elevenlabs: Arc<ElevenLabsClient>,
    pub locatan: Arc<LocatanClient>,
    pub places: Arc<PlaceIndex>,
    pub footfall: Arc<FootfallIndex>,
    pub regions: Arc<RegionStore>,
    pub tiles: Arc<TileCache>,
    pub history: Arc<HistoryStore>,
    /// Requests per user to Gemini and ElevenLabs.
    pub paid_calls: Arc<RateLimiter>,
}

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config = Config::from_env();
    if config.gemini_api_key.is_none() {
        tracing::warn!("GEMINI_API_KEY not set: the advisor answers with the base model only");
    }
    if config.locatan_api_key.is_none() {
        tracing::warn!("LOCATAN_API_KEY not set: scores use the reference table only");
    }
    if config.elevenlabs_api_key.is_none() {
        tracing::warn!("ELEVENLABS_API_KEY not set: voice input and output are disabled");
    }

    let state = build_state(&config);
    if let Err(e) = state.history.init().await {
        tracing::warn!("Chat history database unavailable: {e}");
    }
    // Key checks in the background, so /api/status reports a bad key before anyone uses it.
    {
        let state = state.clone();
        tokio::spawn(async move {
            tokio::join!(
                state.gemini.check_key(),
                state.elevenlabs.check_key(),
                state.locatan.check_key(),
            );
        });
    }

    let cors = CorsLayer::new()
        .allow_origin(
            config
                .frontend_origin
                .parse::<HeaderValue>()
                .expect("invalid FRONTEND_ORIGIN"),
        )
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);

    let app = routes::router()
        .with_state(state)
        .layer(cors)
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http());

    let addr = format!("0.0.0.0:{}", config.port);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    tracing::info!("Listening on http://{addr}");
    axum::serve(listener, app).await.unwrap();
}

fn build_state(config: &Config) -> AppState {
    let data_dir = PathBuf::from(config::var("DATA_DIR").unwrap_or_else(|| "data".into()));
    let cache_dir = PathBuf::from(config::var("CACHE_DIR").unwrap_or_else(|| "cache".into()));
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .expect("HTTP client");

    AppState {
        config: Arc::new(config.clone()),
        jwks: Arc::new(JwksCache::new(&config.auth0_domain)),
        gemini: Arc::new(GeminiClient::new(
            http.clone(),
            config.gemini_api_key.clone(),
            config.gemini_models.clone(),
        )),
        elevenlabs: Arc::new(ElevenLabsClient::new(
            http.clone(),
            config.elevenlabs_api_key.clone(),
            config.elevenlabs_voice_id.clone(),
        )),
        locatan: Arc::new(LocatanClient::new(
            http.clone(),
            config.locatan_api_key.clone(),
            &cache_dir.join("locatan"),
            &data_dir.join("locatan_sample.jsonl"),
        )),
        places: Arc::new(PlaceIndex::load(&data_dir.join("places_catalonia.json"))),
        footfall: Arc::new(sources::footfall::load(
            &data_dir.join("footfall_catalonia.json"),
        )),
        regions: Arc::new(RegionStore::load(&data_dir.join("regions_catalonia.json"))),
        tiles: Arc::new(TileCache::default()),
        history: Arc::new(HistoryStore::new(config.database_url.clone())),
        paid_calls: Arc::new(RateLimiter::new(30, Duration::from_secs(60))),
        http,
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
        Router,
    };
    use serde_json::{json, Value};
    use tower::ServiceExt;

    use super::*;

    fn app() -> Router {
        let config = Config {
            port: 0,
            frontend_origin: "http://localhost:5173".into(),
            auth0_domain: "example.eu.auth0.com".into(),
            auth0_audience: "https://expandia-api".into(),
            gemini_api_key: None,
            gemini_models: vec!["test".into()],
            locatan_api_key: None,
            elevenlabs_api_key: None,
            elevenlabs_voice_id: "voice".into(),
            database_url: None,
        };
        routes::router().with_state(build_state(&config))
    }

    /// Calls the API; `signed_in` adds the test user instead of an Auth0 token.
    async fn call(
        signed_in: bool,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header("Content-Type", "application/json")
            .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
            .unwrap();
        if signed_in {
            req.extensions_mut()
                .insert(auth::TestUser("auth0|test".into()));
        }
        let app = app();
        let res = app.oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn only_health_is_public() {
        assert_eq!(
            call(false, "GET", "/api/health", None).await.0,
            StatusCode::OK
        );
        let (status, body) = call(false, "GET", "/api/sectors", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body["error"].as_str().unwrap().contains("Authorization"));
    }

    #[tokio::test]
    async fn malformed_tokens_are_rejected() {
        // Neither needs a network call: a garbage token and an HS256 token without `kid`.
        let hs256_no_kid = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ4In0.c2ln";
        for token in ["not-a-jwt", hs256_no_kid] {
            let req = Request::builder()
                .uri("/api/sectors")
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap();
            let res = app().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{token}");
        }
    }

    #[tokio::test]
    async fn invalid_input_is_rejected() {
        let grid = json!({ "center": { "lat": 41.6, "lng": 0.6 }, "radius_km": 50, "sector": "cafeterias" });
        assert_eq!(
            call(true, "POST", "/api/viability/grid", Some(grid))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        let unknown = json!({ "lat": 41.6, "lng": 0.6, "sector": "casinos" });
        assert_eq!(
            call(true, "POST", "/api/viability/point", Some(unknown))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(true, "GET", "/api/tiles/flood/T99/1/0/0", None)
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(
                true,
                "GET",
                "/api/places?sector=cafeterias&bbox=-3,39,2,44",
                None
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
    }

    /// Without any API key, points answer from the shipped Locatan sample and the base model.
    #[tokio::test]
    async fn works_offline_with_real_sample_data() {
        let sample = std::fs::read_to_string("data/locatan_sample.jsonl").unwrap();
        let point = sample
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| {
                domain::scoring::LOCATAN_FIELDS
                    .iter()
                    .all(|f| v["v"][*f]["status"] == "ok")
            })
            .unwrap();
        let (lat, lng) = (
            point["k"][0].as_f64().unwrap() / 1e4,
            point["k"][1].as_f64().unwrap() / 1e4,
        );

        let body = json!({ "lat": lat, "lng": lng, "sector": "cafeterias" });
        let (status, p) = call(true, "POST", "/api/viability/point", Some(body)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(p["estimated"], false);
        assert_eq!(p["municipality"], "Lleida");
        assert!(p["score"].as_u64().unwrap() <= 100);
        assert!(p["financial"]["roi_annual_pct"].is_number());

        let ask = json!({ "lat": lat, "lng": lng, "sector": "cafeterias", "message": "Is there much competition?" });
        let (status, a) = call(true, "POST", "/api/advisor", Some(ask)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(a["ai"], false);
        assert!(a["answer"]
            .as_str()
            .unwrap()
            .starts_with("Gemini is not available"));
    }

    #[tokio::test]
    async fn without_a_location_the_advisor_asks_for_one() {
        let ask = json!({ "sector": "gimnasios", "message": "is it a good idea?" });
        let (status, a) = call(true, "POST", "/api/advisor", Some(ask)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(a["needsLocation"], true);
        assert!(a["verdict"].is_null());
    }
}
