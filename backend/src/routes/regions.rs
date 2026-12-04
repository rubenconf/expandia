//! Catalan comarques (counties) for the overview map: boundaries and the number of competitors
//! of a sector in each one.

use std::{collections::HashMap, path::Path, sync::Mutex};

use axum::{
    extract::{Query, State},
    http::header,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    auth::AuthUser,
    error::AppError,
    routes::expansion::{clean_brand, sector_by_id},
    sources::places::PlaceKind,
    AppState,
};

type Ring = Vec<[f64; 2]>;

/// Cached competitor counts (sector × brand) before the cache is emptied.
const MAX_CACHED_COUNTS: usize = 256;

struct Region {
    id: String,
    name: String,
    /// Polygons as an outer ring followed by its holes.
    polygons: Vec<Vec<Ring>>,
    bbox: [f64; 4],
}

impl Region {
    fn contains(&self, lng: f64, lat: f64) -> bool {
        let [w, s, e, n] = self.bbox;
        (w..=e).contains(&lng)
            && (s..=n).contains(&lat)
            && self.polygons.iter().any(|rings| {
                rings.first().is_some_and(|outer| in_ring(lng, lat, outer))
                    && !rings[1..].iter().any(|hole| in_ring(lng, lat, hole))
            })
    }
}

fn in_ring(x: f64, y: f64, ring: &Ring) -> bool {
    let mut inside = false;
    for (i, &[xi, yi]) in ring.iter().enumerate() {
        let [xj, yj] = ring[(i + ring.len() - 1) % ring.len()];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
    }
    inside
}

fn polygons(geometry: &Value) -> Vec<Vec<Ring>> {
    let ring = |r: &Value| -> Ring {
        r.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some([p[0].as_f64()?, p[1].as_f64()?]))
            .collect()
    };
    let polygon =
        |p: &Value| -> Vec<Ring> { p.as_array().into_iter().flatten().map(ring).collect() };
    let coordinates = &geometry["coordinates"];
    match geometry["type"].as_str() {
        Some("Polygon") => vec![polygon(coordinates)],
        Some("MultiPolygon") => coordinates
            .as_array()
            .into_iter()
            .flatten()
            .map(polygon)
            .collect(),
        _ => Vec::new(),
    }
}

pub struct RegionStore {
    regions: Vec<Region>,
    /// GeoJSON FeatureCollection served as is.
    geojson: Vec<u8>,
    counts: Mutex<HashMap<String, Value>>,
}

impl RegionStore {
    pub fn load(path: &Path) -> Self {
        let raw =
            std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let v: Value = serde_json::from_slice(&raw).expect("invalid regions file");
        let mut regions = Vec::new();
        let mut features = Vec::new();
        for r in v["regions"].as_array().into_iter().flatten() {
            let id = r["id"].as_str().unwrap_or_default().to_string();
            let name = r["name"].as_str().unwrap_or_default().to_string();
            let polygons = polygons(&r["geometry"]);
            let bbox = polygons.iter().flatten().flatten().fold(
                [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
                |b, p| {
                    [
                        b[0].min(p[0]),
                        b[1].min(p[1]),
                        b[2].max(p[0]),
                        b[3].max(p[1]),
                    ]
                },
            );
            features.push(json!({
                "type": "Feature",
                "id": id.parse::<u32>().unwrap_or(0),
                "properties": { "id": id, "name": name },
                "geometry": r["geometry"],
            }));
            regions.push(Region {
                id,
                name,
                polygons,
                bbox,
            });
        }
        tracing::info!("Regions: {} comarques", regions.len());
        let geojson = json!({ "type": "FeatureCollection", "features": features }).to_string();
        Self {
            regions,
            geojson: geojson.into_bytes(),
            counts: Mutex::new(HashMap::new()),
        }
    }

    fn region_of(&self, lng: f64, lat: f64) -> Option<usize> {
        self.regions.iter().position(|r| r.contains(lng, lat))
    }
}

pub async fn geometry(_user: AuthUser, State(state): State<AppState>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        state.regions.geojson.clone(),
    )
}

#[derive(Deserialize)]
pub struct CompetitorsQuery {
    sector: String,
    brand: Option<String>,
}

#[derive(Serialize)]
struct RegionCount<'a> {
    id: &'a str,
    name: &'a str,
    competitors: usize,
}

/// GET /api/regions?sector&brand: competitors (businesses of the sector that are not the
/// brand's) per comarca.
pub async fn competitors(
    _user: AuthUser,
    State(state): State<AppState>,
    Query(q): Query<CompetitorsQuery>,
) -> Result<Json<Value>, AppError> {
    let sector = sector_by_id(&q.sector)?;
    let brand = clean_brand(q.brand.as_deref());
    let brand = brand.as_deref();
    let key = format!("{}|{}", sector.id, brand.unwrap_or("").to_lowercase());
    if let Some(cached) = state.regions.counts.lock().unwrap().get(&key) {
        return Ok(Json(cached.clone()));
    }

    let store = &state.regions;
    let places = state
        .places
        .query(sector, brand, state.places.bounds())
        .unwrap_or_default();
    let mut counts = vec![0; store.regions.len()];
    for p in places.iter().filter(|p| p.kind == PlaceKind::Competitor) {
        if let Some(i) = store.region_of(p.lng, p.lat) {
            counts[i] += 1;
        }
    }
    let regions: Vec<RegionCount> = store
        .regions
        .iter()
        .zip(counts)
        .map(|(r, competitors)| RegionCount {
            id: &r.id,
            name: &r.name,
            competitors,
        })
        .collect();
    let out = json!({ "regions": regions });
    let mut counts = store.counts.lock().unwrap();
    // One entry per sector and brand: bounded so arbitrary brands cannot grow it forever.
    if counts.len() >= MAX_CACHED_COUNTS {
        counts.clear();
    }
    counts.insert(key, out.clone());
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cities_fall_in_their_comarca() {
        let store = RegionStore::load(Path::new("data/regions_catalonia.json"));
        assert!(store.regions.len() >= 42);
        let name = |lng, lat| {
            store
                .region_of(lng, lat)
                .map(|i| store.regions[i].name.as_str())
        };
        assert_eq!(name(0.6247, 41.614), Some("Segrià"));
        assert_eq!(name(2.1686, 41.3874), Some("Barcelonès"));
        assert_eq!(name(2.8214, 41.9794), Some("Gironès"));
    }
}
