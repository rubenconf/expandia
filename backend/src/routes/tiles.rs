//! Official MITECO flood zone tiles (SNCZI WMS via IDEE), proxied unchanged and cached in memory:
//! the WMS is slow and sends no cache headers.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::header,
    response::IntoResponse,
};

use crate::{auth::AuthUser, error::AppError, AppState};

const WMS: &str = "https://servicios.idee.es/wms-inspire/riesgos-naturales/inundaciones";
const TILE_PX: &str = "512";
const MAX_TILES: usize = 600;
const WEB_MERCATOR_HALF: f64 = 20_037_508.342_789_244;

/// Keeps the most recent tiles in memory.
#[derive(Default)]
pub struct TileCache(Mutex<(HashMap<String, Bytes>, VecDeque<String>)>);

impl TileCache {
    fn get(&self, key: &str) -> Option<Bytes> {
        self.0.lock().ok()?.0.get(key).cloned()
    }

    fn put(&self, key: String, bytes: Bytes) {
        let Ok(mut guard) = self.0.lock() else { return };
        let (tiles, order) = &mut *guard;
        if tiles.insert(key.clone(), bytes).is_none() {
            order.push_back(key);
        }
        while order.len() > MAX_TILES {
            if let Some(oldest) = order.pop_front() {
                tiles.remove(&oldest);
            }
        }
    }
}

/// EPSG:3857 bounds of an XYZ tile.
fn tile_bbox(z: u32, x: u32, y: u32) -> [f64; 4] {
    let size = 2.0 * WEB_MERCATOR_HALF / f64::from(1u32 << z);
    let min_x = -WEB_MERCATOR_HALF + f64::from(x) * size;
    let max_y = WEB_MERCATOR_HALF - f64::from(y) * size;
    [min_x, max_y - size, min_x + size, max_y]
}

/// GET /api/tiles/flood/{period}/{z}/{x}/{y} with period T10, T100 or T500.
pub async fn flood(
    _user: AuthUser,
    State(state): State<AppState>,
    Path((period, z, x, y)): Path<(String, u32, u32, u32)>,
) -> Result<impl IntoResponse, AppError> {
    if !matches!(period.as_str(), "T10" | "T100" | "T500") {
        return Err(AppError::BadRequest(format!("invalid period: {period}")));
    }
    if z > 22 || x >= (1 << z) || y >= (1 << z) {
        return Err(AppError::BadRequest("tile out of range".into()));
    }
    let key = format!("{period}/{z}/{x}/{y}");
    let bytes = match state.tiles.get(&key) {
        Some(b) => b,
        None => {
            let b = fetch(&state.http, &period, tile_bbox(z, x, y)).await?;
            state.tiles.put(key, b.clone());
            b
        }
    };
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "private, max-age=86400"),
        ],
        bytes,
    ))
}

async fn fetch(http: &reqwest::Client, period: &str, bbox: [f64; 4]) -> Result<Bytes, AppError> {
    let layer = format!("NZ.Flood.Fluvial{period}");
    let bbox = bbox.map(|v| v.to_string()).join(",");
    let resp = http
        .get(WMS)
        .query(&[
            ("SERVICE", "WMS"),
            ("VERSION", "1.3.0"),
            ("REQUEST", "GetMap"),
            ("LAYERS", &layer),
            ("STYLES", ""),
            ("CRS", "EPSG:3857"),
            ("BBOX", &bbox),
            ("WIDTH", TILE_PX),
            ("HEIGHT", TILE_PX),
            ("FORMAT", "image/png"),
            ("TRANSPARENT", "TRUE"),
        ])
        .send()
        .await
        .map_err(|e| AppError::Upstream(format!("IDEE: {e}")))?;
    let is_png = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.starts_with("image/png"));
    if !resp.status().is_success() || !is_png {
        return Err(AppError::Upstream(format!("IDEE {}", resp.status())));
    }
    resp.bytes()
        .await
        .map_err(|e| AppError::Upstream(format!("IDEE: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_bounds() {
        let [a, b, c, d] = tile_bbox(0, 0, 0);
        assert_eq!([a, b, c, d].map(f64::abs), [WEB_MERCATOR_HALF; 4]);
        let [a, b, c, d] = tile_bbox(1, 1, 1);
        assert!(a.abs() < 1e-6 && d.abs() < 1e-6);
        assert!((c - WEB_MERCATOR_HALF).abs() < 1e-6 && (b + WEB_MERCATOR_HALF).abs() < 1e-6);
    }

    #[test]
    fn cache_evicts_the_oldest_tile() {
        let cache = TileCache::default();
        for i in 0..=MAX_TILES {
            cache.put(format!("k{i}"), Bytes::from_static(b"x"));
        }
        assert!(cache.get("k0").is_none());
        assert!(cache.get(&format!("k{MAX_TILES}")).is_some());
    }
}
