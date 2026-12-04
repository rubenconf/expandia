//! Locatan client (`POST /v1/fetch/batch`). Fields are cached per point in memory and in a JSON
//! Lines file, so each point is downloaded once. Missing points are fetched in the background in batches of
//! 25; callers wait up to a deadline and get whatever has arrived (`pending` = ask again).

use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, Write},
    path::Path,
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use serde_json::{json, Value};
use tokio::sync::{Mutex, Semaphore};

use super::health::{reason, Health};
use crate::error::AppError;

const BATCH_URL: &str = "https://www.locatan.com/v1/fetch/batch";
/// Locations per batch (API limit).
const BATCH_SIZE: usize = 25;
/// Concurrent batches (Locatan slows down with more).
const MAX_PARALLEL: usize = 6;

/// Coordinates rounded to 1e-4° (~10 m).
type Point = (i64, i64);
/// A point and the fields requested for it.
type Request = (i64, i64, String);
/// Index of the requested point in its batch and its fields.
type Answer = (usize, serde_json::Map<String, Value>);

pub struct LocatanClient {
    http: reqwest::Client,
    api_key: Option<String>,
    cache: Mutex<HashMap<Point, serde_json::Map<String, Value>>>,
    inflight: Mutex<HashSet<Request>>,
    /// Locatan rejected the key (401/403): serve the cache only instead of retrying.
    rejected: AtomicBool,
    slots: Arc<Semaphore>,
    disk: Option<StdMutex<std::fs::File>>,
    last_error: Mutex<Option<String>>,
    pub health: Health,
}

pub struct Fetched {
    /// Same order as the requested points; None = not available (yet).
    pub fields: Vec<Option<Value>>,
    /// Some points are still downloading.
    pub pending: bool,
}

fn point(lat: f64, lng: f64) -> Point {
    ((lat * 1e4).round() as i64, (lng * 1e4).round() as i64)
}

fn request(lat: f64, lng: f64, fields: &[&str]) -> Request {
    let (la, ln) = point(lat, lng);
    (la, ln, fields.join(","))
}

/// One fact of the batch API in the cached shape: `{status: "ok", value, attribution,
/// dataset_vintage}`, `{status: "absent"}` when Locatan knows there is no value, and
/// `{status: "unavailable"}` when the point is outside the coverage Locatan has loaded.
fn normalize(fact: &Value, citations: &Value) -> Value {
    let data = &fact["value"]["data"];
    let number = data["amount"]
        .as_f64()
        .or_else(|| data["count"].as_f64())
        .or_else(|| data["value"].as_f64())
        .or_else(|| data.as_f64());
    match (fact["status"].as_str(), number) {
        (Some("known"), Some(value)) => {
            let mut out = json!({ "status": "ok", "value": value });
            if let Some(cite) = fact["evidence"][0].as_str().map(|id| &citations[id]) {
                if let Some(a) = cite["attribution"].as_str() {
                    out["attribution"] = a.into();
                }
                if let Some(e) = cite["edition"].as_str() {
                    out["dataset_vintage"] = e.into();
                }
            }
            out
        }
        (Some("known"), None) => json!({ "status": "absent", "value": null }),
        _ => json!({ "status": "unavailable", "value": null }),
    }
}

/// `(index of the requested point, its fields)` for every item of a batch response.
fn parse_batch(body: &Value) -> Vec<Answer> {
    body["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let index = item["target_index"].as_u64()? as usize;
            let facts = item["facts"].as_object()?;
            let fields = facts
                .iter()
                .map(|(name, fact)| (name.clone(), normalize(fact, &body["citations"])))
                .collect();
            Some((index, fields))
        })
        .collect()
}

impl LocatanClient {
    /// `sample` holds real recorded answers shipped with the repo, so the app works without a key.
    pub fn configured(&self) -> bool {
        self.api_key.is_some()
    }

    /// Checks the key with a one-point request.
    pub async fn check_key(&self) {
        let Some(api_key) = &self.api_key else { return };
        let body = json!({
            "locations": [{ "lat": 41.6176, "lng": 0.62 }],
            "fields": ["net_income_per_capita_eur"],
        });
        let _ = self.batch(api_key, &body).await;
    }

    pub fn new(
        http: reqwest::Client,
        api_key: Option<String>,
        cache_dir: &Path,
        sample: &Path,
    ) -> Self {
        let path = cache_dir.join("points.jsonl");
        let mut cache = HashMap::new();
        for file in [sample, path.as_path()] {
            let Ok(f) = std::fs::File::open(file) else {
                continue;
            };
            for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if let (Some(la), Some(ln), Some(fields)) =
                    (v["k"][0].as_i64(), v["k"][1].as_i64(), v["v"].as_object())
                {
                    let entry: &mut serde_json::Map<_, _> = cache.entry((la, ln)).or_default();
                    entry.extend(fields.clone());
                }
            }
        }
        tracing::info!("Locatan: {} cached points", cache.len());
        let disk = std::fs::create_dir_all(cache_dir)
            .and_then(|_| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
            })
            .ok()
            .map(StdMutex::new);
        Self {
            http,
            api_key,
            cache: Mutex::new(cache),
            inflight: Mutex::new(HashSet::new()),
            rejected: AtomicBool::new(false),
            slots: Arc::new(Semaphore::new(MAX_PARALLEL)),
            disk,
            last_error: Mutex::new(None),
            health: Health::default(),
        }
    }

    async fn cached(&self, points: &[(f64, f64)], fields: &[&str]) -> Vec<Option<Value>> {
        let cache = self.cache.lock().await;
        points
            .iter()
            .map(|&(lat, lng)| {
                let all = cache.get(&point(lat, lng))?;
                let subset: serde_json::Map<String, Value> = fields
                    .iter()
                    .map(|f| all.get(*f).map(|v| (f.to_string(), v.clone())))
                    .collect::<Option<_>>()?;
                Some(Value::Object(subset))
            })
            .collect()
    }

    /// `fields` for every point: cached ones at once, missing ones downloaded in the background
    /// and awaited for at most `wait`.
    pub async fn fetch(
        self: &Arc<Self>,
        points: &[(f64, f64)],
        fields: &'static [&'static str],
        wait: Duration,
    ) -> Result<Fetched, AppError> {
        let cached = self.cached(points, fields).await;
        // Without a key only cached points are known; the rest fall back to reference values.
        let api_key = self
            .api_key
            .clone()
            .filter(|_| !self.rejected.load(Ordering::Relaxed));
        let Some(api_key) = api_key else {
            return Ok(Fetched {
                fields: cached,
                pending: false,
            });
        };
        if cached.iter().all(Option::is_some) {
            return Ok(Fetched {
                fields: cached,
                pending: false,
            });
        }

        let mut missing = Vec::new();
        {
            let mut inflight = self.inflight.lock().await;
            for (p, c) in points.iter().zip(&cached) {
                if c.is_none() && inflight.insert(request(p.0, p.1, fields)) {
                    missing.push(*p);
                }
            }
        }
        let download = (!missing.is_empty()).then(|| {
            let this = Arc::clone(self);
            tokio::spawn(async move { this.download(missing, fields, api_key).await })
        });
        match download {
            Some(task) => {
                let _ = tokio::time::timeout(wait, task).await;
            }
            // Another request is downloading them: poll the cache until the deadline.
            None => {
                let deadline = tokio::time::Instant::now() + wait;
                while tokio::time::Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    if self
                        .cached(points, fields)
                        .await
                        .iter()
                        .all(Option::is_some)
                    {
                        break;
                    }
                }
            }
        }

        let fetched = self.cached(points, fields).await;
        let pending = {
            let inflight = self.inflight.lock().await;
            points
                .iter()
                .zip(&fetched)
                .any(|(p, f)| f.is_none() && inflight.contains(&request(p.0, p.1, fields)))
        };
        if !pending && fetched.iter().all(Option::is_none) {
            if let Some(e) = self.last_error.lock().await.clone() {
                return Err(AppError::Upstream(e));
            }
        }
        Ok(Fetched {
            fields: fetched,
            pending,
        })
    }

    async fn download(
        self: Arc<Self>,
        points: Vec<(f64, f64)>,
        fields: &'static [&'static str],
        api_key: String,
    ) {
        let mut tasks = tokio::task::JoinSet::new();
        for chunk in points.chunks(BATCH_SIZE) {
            let chunk = chunk.to_vec();
            let this = Arc::clone(&self);
            let api_key = api_key.clone();
            tasks.spawn(async move {
                let _permit = this.slots.clone().acquire_owned().await;
                let body = json!({
                    "locations": chunk.iter().map(|p| json!({ "lat": p.0, "lng": p.1 })).collect::<Vec<_>>(),
                    "fields": fields,
                });
                let result = this.batch(&api_key, &body).await;
                this.store(&chunk, fields, result).await;
            });
        }
        while tasks.join_next().await.is_some() {}
    }

    async fn batch(&self, api_key: &str, body: &Value) -> Result<Vec<Answer>, AppError> {
        let resp = self
            .http
            .post(BATCH_URL)
            .bearer_auth(api_key)
            .json(body)
            .send()
            .await
            .map_err(|e| {
                self.health.fail(if e.is_timeout() {
                    "Timed out"
                } else {
                    "Unreachable"
                });
                AppError::Upstream(format!("Locatan: {e}"))
            })?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if matches!(status.as_u16(), 401 | 403) && !self.rejected.swap(true, Ordering::Relaxed) {
            tracing::error!("Locatan rejected LOCATAN_API_KEY ({status}): using cached data only");
        }
        if !status.is_success() {
            self.health.fail(reason(status.as_u16()));
            let message = body["error"]["message"].as_str().unwrap_or("");
            return Err(AppError::Upstream(format!("Locatan {status}: {message}")));
        }
        self.health.ok();
        Ok(parse_batch(&body))
    }

    async fn store(
        &self,
        chunk: &[(f64, f64)],
        fields: &[&str],
        result: Result<Vec<Answer>, AppError>,
    ) {
        match result {
            Ok(results) => {
                let mut lines = String::new();
                let mut cache = self.cache.lock().await;
                for (index, fields) in results {
                    let Some(&(lat, lng)) = chunk.get(index) else {
                        continue;
                    };
                    let key = point(lat, lng);
                    let entry = cache.entry(key).or_default();
                    // Unavailable fields stay in memory only (so they are not asked for again
                    // until a restart) and never replace a value that is already known.
                    let mut known = serde_json::Map::new();
                    for (name, field) in fields {
                        if field["status"] == "unavailable" {
                            entry.entry(name).or_insert(field);
                        } else {
                            known.insert(name.clone(), field.clone());
                            entry.insert(name, field);
                        }
                    }
                    if !known.is_empty() {
                        lines.push_str(&json!({ "k": [key.0, key.1], "v": known }).to_string());
                        lines.push('\n');
                    }
                }
                drop(cache);
                if let Some(Ok(mut f)) = self.disk.as_ref().map(StdMutex::lock) {
                    let _ = f.write_all(lines.as_bytes());
                }
                *self.last_error.lock().await = None;
            }
            Err(e) => {
                tracing::warn!("{e}");
                let message = match e {
                    AppError::Upstream(m) => m,
                    e => e.to_string(),
                };
                *self.last_error.lock().await = Some(message);
            }
        }
        let mut inflight = self.inflight.lock().await;
        for &(lat, lng) in chunk {
            inflight.remove(&request(lat, lng, fields));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_answers_are_normalized() {
        let body = json!({
            "citations": { "ev_ine_adrh": { "attribution": "INE ADRH", "edition": "2024" } },
            "items": [{
                "target_index": 1,
                "facts": {
                    "net_income_per_capita_eur": {
                        "status": "known",
                        "evidence": ["ev_ine_adrh"],
                        "value": { "type": "quantity", "data": { "amount": 26650.6, "unit": "EUR" } }
                    },
                    "population": { "status": "outside_coverage", "evidence": ["ev_admin_unloaded"] }
                }
            }]
        });
        let items = parse_batch(&body);
        assert_eq!(items.len(), 1);
        let (index, fields) = &items[0];
        assert_eq!(*index, 1);
        let income = &fields["net_income_per_capita_eur"];
        assert_eq!(income["status"], "ok");
        assert_eq!(income["value"], 26650.6);
        assert_eq!(income["attribution"], "INE ADRH");
        assert_eq!(income["dataset_vintage"], "2024");
        assert_eq!(fields["population"]["status"], "unavailable");
    }
}
