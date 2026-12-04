//! Footfall, accessibility and distances of a location.
//!
//! - Footfall index (0-100): weighted count of OSM traffic generators within 500 m (transit
//!   stops, shops, schools, offices, urban roads), from `data/footfall_catalonia.json`.
//! - Difficult access: no urban road and almost no activity nearby, a mountain area with little
//!   activity, or a municipality under 800 residents. The index is then capped at 11.
//! - Haversine distances to the nearest competitor and own location.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::{
    domain::reference::distance_km,
    sources::places::{Place, PlaceKind},
};

const SOURCE: &str = "OpenStreetMap (Geofabrik Catalonia extract) · © OpenStreetMap contributors";
const RADIUS_M: f64 = 500.0;
/// An own location closer than this (m) cannibalizes the new one.
const CANNIBALIZATION_M: f64 = 600.0;
pub const MIN_POPULATION: f64 = 800.0;
const MOUNTAIN_ELEVATION_M: f64 = 900.0;
const DIFFICULT_ACCESS_MAX: u8 = 11;

/// Same order as the counts in `data/footfall_catalonia.json`.
const TYPES: [&str; 7] = [
    "transit",
    "shop",
    "school",
    "office",
    "road_primary",
    "road_secondary",
    "pedestrian",
];
/// Traffic weight of each type.
const WEIGHTS: [f64; 7] = [5.0, 1.0, 4.0, 1.5, 2.0, 1.5, 2.5];
/// Weighted sum at which the index reaches ~63 (Lleida centre ≈ 95, an average
/// neighbourhood ≈ 50).
const SATURATION: f64 = 350.0;
/// Spatial index bucket (~1 km).
const BUCKET_DEG: f64 = 0.01;

/// (lat, lng, type) of a traffic generator.
type Generator = (f32, f32, u8);

/// Traffic generators grouped by bucket.
#[derive(Default)]
pub struct FootfallIndex {
    buckets: HashMap<(i32, i32), Vec<Generator>>,
}

impl FootfallIndex {
    /// Builds the index from (lat, lng, type) points.
    pub fn new(points: impl IntoIterator<Item = (f64, f64, u8)>) -> Self {
        let mut index = Self::default();
        for (lat, lng, t) in points {
            index
                .buckets
                .entry(bucket(lat, lng))
                .or_default()
                .push((lat as f32, lng as f32, t));
        }
        index
    }

    fn counts(&self, lat: f64, lng: f64, radius_m: f64) -> [usize; 7] {
        let mut out = [0usize; 7];
        let (bi, bj) = bucket(lat, lng);
        let km = radius_m / 1000.0;
        for di in -1..=1 {
            for dj in -1..=1 {
                let Some(pts) = self.buckets.get(&(bi + di, bj + dj)) else {
                    continue;
                };
                for &(la, ln, t) in pts {
                    if distance_km(lat, lng, la as f64, ln as f64) <= km {
                        if let Some(c) = out.get_mut(t as usize) {
                            *c += 1;
                        }
                    }
                }
            }
        }
        out
    }
}

fn bucket(lat: f64, lng: f64) -> (i32, i32) {
    (
        (lat / BUCKET_DEG).floor() as i32,
        (lng / BUCKET_DEG).floor() as i32,
    )
}

#[derive(Serialize, Clone, Debug)]
pub struct NearestPlace {
    pub meters: f64,
    pub name: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct LocationMetrics {
    /// Footfall / traffic index 0-100 (forced < 12 with difficult access).
    pub footfall_index: u8,
    /// Traffic generators within 500 m, by type.
    pub counts_500m: HashMap<&'static str, usize>,
    pub difficult_access: bool,
    /// "urban" | "suburban" | "rural" | "isolated" | "mountain"
    pub environment: &'static str,
    /// Why access is difficult (empty if it is not).
    pub access_reasons: Vec<String>,
    pub elevation_m: Option<f64>,
    pub municipality_population: Option<f64>,
    pub nearest_own: Option<NearestPlace>,
    pub cannibalization: bool,
    /// e.g. "240 m (Taller Rodi)".
    pub nearest_competitor_text: String,
    pub source: &'static str,
}

fn nearest(lat: f64, lng: f64, places: &[Place], kind: PlaceKind) -> Option<NearestPlace> {
    places
        .iter()
        .filter(|p| p.kind == kind)
        .map(|p| (distance_km(lat, lng, p.lat, p.lng) * 1000.0, p))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(m, p)| NearestPlace {
            meters: m.round(),
            name: p.name.clone().or_else(|| p.brand.clone()),
        })
}

pub fn fmt_distance(m: f64) -> String {
    if m < 1000.0 {
        format!("{} m", m.round() as i64)
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

/// `fields` are the point's Locatan fields (municipality population), `elevation_m` its ICGC
/// elevation and `places` the businesses around it (None if unknown).
pub fn location_metrics(
    lat: f64,
    lng: f64,
    index: &FootfallIndex,
    fields: Option<&Value>,
    elevation_m: Option<f64>,
    places: Option<&[Place]>,
) -> LocationMetrics {
    let counts = index.counts(lat, lng, RADIUS_M);
    let weighted: f64 = counts.iter().zip(WEIGHTS).map(|(c, w)| *c as f64 * w).sum();
    let mut footfall = (100.0 * (1.0 - (-weighted / SATURATION).exp())).round() as u8;

    let population = fields
        .and_then(|f| {
            let p = &f["population"];
            (p["status"].as_str() == Some("ok")).then(|| p["value"].as_f64())
        })
        .flatten();
    let roads = counts[4] + counts[5] + counts[6];
    let shops = counts[1];

    let mut reasons = Vec::new();
    if roads == 0 && shops < 3 {
        reasons
            .push("No urban road network within 500 m (open field or isolated area)".to_string());
    }
    let mountain = elevation_m.is_some_and(|e| e > MOUNTAIN_ELEVATION_M) && footfall < 40;
    if mountain {
        reasons.push(format!(
            "Mountain area ({} m above sea level) with little activity",
            elevation_m.unwrap_or(0.0).round() as i64
        ));
    }
    if population.is_some_and(|p| p < MIN_POPULATION) {
        reasons.push(format!(
            "Very low population (municipality of {} residents)",
            population.unwrap_or(0.0).round() as i64
        ));
    }
    let difficult = !reasons.is_empty();
    if difficult {
        footfall = footfall.min(DIFFICULT_ACCESS_MAX);
    }
    let environment = if mountain {
        "mountain"
    } else if difficult {
        "isolated"
    } else if footfall < 20 || population.is_some_and(|p| p < 5_000.0) {
        "rural"
    } else if footfall < 50 {
        "suburban"
    } else {
        "urban"
    };

    let competitor = places.and_then(|p| nearest(lat, lng, p, PlaceKind::Competitor));
    let own = places.and_then(|p| nearest(lat, lng, p, PlaceKind::Own));
    let cannibalization = own.as_ref().is_some_and(|o| o.meters < CANNIBALIZATION_M);
    let nearest_competitor_text = match (&competitor, places.is_some()) {
        (Some(c), _) => {
            let name = c.name.clone().unwrap_or_else(|| "unnamed".into());
            if c.meters > 3000.0 && footfall < 20 {
                format!("{} ({name}; no nearby demand)", fmt_distance(c.meters))
            } else {
                format!("{} ({name})", fmt_distance(c.meters))
            }
        }
        (None, true) => "None in the area (no nearby competition)".into(),
        (None, false) => "No data".into(),
    };

    LocationMetrics {
        footfall_index: footfall,
        counts_500m: TYPES.iter().copied().zip(counts).collect(),
        difficult_access: difficult,
        environment,
        access_reasons: reasons,
        elevation_m,
        municipality_population: population,
        nearest_own: own,
        cannibalization,
        nearest_competitor_text,
        source: SOURCE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn population(n: f64) -> Value {
        json!({ "population": { "value": n, "status": "ok" } })
    }

    #[test]
    fn city_centre_is_busy_and_fields_are_not() {
        let index =
            crate::sources::footfall::load(std::path::Path::new("data/footfall_catalonia.json"));
        let pop = population(146_000.0);
        let centre = location_metrics(41.6146, 0.6253, &index, Some(&pop), Some(160.0), Some(&[]));
        let field = location_metrics(41.62, 0.53, &index, Some(&pop), Some(180.0), Some(&[]));
        assert!(centre.footfall_index >= 80, "{}", centre.footfall_index);
        assert_eq!(centre.environment, "urban");
        assert!(!centre.difficult_access);
        assert!(field.footfall_index < 12, "{}", field.footfall_index);
    }

    #[test]
    fn small_villages_and_mountains_are_difficult_access() {
        let empty = FootfallIndex::default();
        let village = location_metrics(41.6, 0.6, &empty, Some(&population(500.0)), None, None);
        assert!(village.difficult_access && village.footfall_index < 12);
        let pop = population(20_000.0);
        let mountain = location_metrics(42.5, 1.0, &empty, Some(&pop), Some(1500.0), None);
        assert_eq!(mountain.environment, "mountain");
    }

    #[test]
    fn distances_and_cannibalization() {
        let place = |lat: f64, kind, name: &str| Place {
            osm_id: "n/1".into(),
            lat,
            lng: 0.62,
            name: Some(name.into()),
            brand: None,
            kind,
            category: None,
        };
        let places = [
            place(41.61216, PlaceKind::Competitor, "Taller Rodi"),
            place(41.6145, PlaceKind::Own, "Own"),
        ];
        let m = location_metrics(
            41.61,
            0.62,
            &FootfallIndex::default(),
            None,
            None,
            Some(&places),
        );
        assert_eq!(m.nearest_competitor_text, "240 m (Taller Rodi)");
        assert!(m.cannibalization);
    }
}
