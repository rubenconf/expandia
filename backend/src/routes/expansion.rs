//! Sector catalog, business locations, the viability heatmap grid and the analysis of a point.

use std::time::Duration;

use axum::{
    extract::{Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    auth::AuthUser,
    domain::financial::{self, Financials, Verdict},
    domain::footfall::{self, LocationMetrics},
    domain::reference::distance_km,
    domain::scoring::{self, FloodLevel, PointScore, LOCATAN_FIELDS},
    domain::sectors::{self, Sector, SECTORS},
    error::AppError,
    sources::places::{Bbox, Place},
    AppState,
};

/// Grid steps (degrees); the smallest that keeps each axis within `MAX_CELLS_PER_AXIS` is used.
const GRID_STEPS: &[f64] = &[
    0.001, 0.0015, 0.002, 0.003, 0.005, 0.0075, 0.01, 0.015, 0.02, 0.03, 0.05,
];
const MAX_CELLS_PER_AXIS: f64 = 10.0;
const GRID_RADIUS_KM: std::ops::RangeInclusive<f64> = 0.5..=10.0;
/// The grid answers with what Locatan has after this; the client asks again for the rest.
const GRID_WAIT: Duration = Duration::from_millis(2500);
const POINT_WAIT: Duration = Duration::from_secs(20);
/// Businesses beyond the circle still compete with the cells on its edge.
const PLACES_MARGIN_KM: f64 = 2.0;
/// Nearest competitor and own location are searched within this distance.
const NEAREST_SEARCH_KM: f64 = 6.0;
const NEARBY_KM: f64 = 2.0;
const ELEVATION_FIELDS: &[&str] = &["elevation_m"];

pub fn sector_by_id(id: &str) -> Result<&'static Sector, AppError> {
    sectors::by_id(id).ok_or_else(|| AppError::BadRequest(format!("unknown sector: {id}")))
}

pub fn clean_brand(brand: Option<&str>) -> Option<String> {
    brand
        .map(|b| b.trim().chars().take(60).collect::<String>())
        .filter(|b| !b.is_empty())
}

pub async fn sectors(_user: AuthUser) -> Json<&'static [Sector]> {
    Json(SECTORS)
}

#[derive(Deserialize)]
pub struct PlacesQuery {
    sector: String,
    brand: Option<String>,
    /// west,south,east,north
    bbox: String,
}

pub async fn places(
    _user: AuthUser,
    State(state): State<AppState>,
    Query(q): Query<PlacesQuery>,
) -> Result<Json<Vec<Place>>, AppError> {
    let sector = sector_by_id(&q.sector)?;
    let bbox = Bbox::parse(&q.bbox)?;
    let brand = clean_brand(q.brand.as_deref());
    let places = state.places.query(sector, brand.as_deref(), bbox);
    Ok(Json(places.unwrap_or_default()))
}

#[derive(Deserialize, Clone, Copy)]
pub struct LatLng {
    lat: f64,
    lng: f64,
}

#[derive(Deserialize)]
pub struct GridRequest {
    center: LatLng,
    radius_km: f64,
    sector: String,
    brand: Option<String>,
    /// Warm-up request: answer at once and keep downloading in the background.
    #[serde(default)]
    prefetch: bool,
}

#[derive(Serialize)]
pub struct GridCell {
    /// Row 0 is the southernmost, column 0 the westernmost.
    row: usize,
    col: usize,
    lat: f64,
    lng: f64,
    score: u8,
    flood: FloodLevel,
    competitors: usize,
    estimated: bool,
}

#[derive(Serialize)]
pub struct GridResponse {
    step: f64,
    rows: usize,
    cols: usize,
    /// [west, south, east, north] outer edges of the grid.
    bounds: [f64; 4],
    /// [lng, lat] of the circle center.
    center: [f64; 2],
    radius_km: f64,
    cells: Vec<GridCell>,
    /// Some cells are still downloading: ask again.
    pending: bool,
    error: Option<String>,
}

/// Grid cells of a circle, aligned to multiples of the step so that panning reuses cached points.
pub struct Circle {
    pub step: f64,
    pub lats: Vec<f64>,
    pub lngs: Vec<f64>,
    /// (row, col) of each point inside the circle.
    pub cells: Vec<(usize, usize)>,
    pub points: Vec<(f64, f64)>,
}

pub fn circle(lat: f64, lng: f64, radius_km: f64) -> Circle {
    let area = Bbox::around(lat, lng, radius_km);
    let span = (area.east - area.west).max(area.north - area.south);
    let step = GRID_STEPS
        .iter()
        .copied()
        .find(|s| span / s <= MAX_CELLS_PER_AXIS)
        .unwrap_or(GRID_STEPS[GRID_STEPS.len() - 1]);
    let axis = |lo: f64, hi: f64| -> Vec<f64> {
        ((lo / step).floor() as i64..(hi / step).ceil() as i64)
            .map(|i| (i as f64 + 0.5) * step)
            .collect()
    };
    let lats = axis(area.south, area.north);
    let lngs = axis(area.west, area.east);
    // Half a cell of margin so the edge of the heatmap blends in.
    let limit = radius_km + step * 111.0 * lat.to_radians().cos() * 0.75;
    let mut cells = Vec::new();
    let mut points = Vec::new();
    for (r, &la) in lats.iter().enumerate() {
        for (c, &ln) in lngs.iter().enumerate() {
            if distance_km(lat, lng, la, ln) <= limit {
                cells.push((r, c));
                points.push((la, ln));
            }
        }
    }
    Circle {
        step,
        lats,
        lngs,
        cells,
        points,
    }
}

pub async fn grid(
    _user: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<GridRequest>,
) -> Result<Json<GridResponse>, AppError> {
    let sector = sector_by_id(&req.sector)?;
    let brand = clean_brand(req.brand.as_deref());
    let LatLng { lat, lng } = req.center;
    if !(-85.0..=85.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return Err(AppError::BadRequest("center out of range".into()));
    }
    if !GRID_RADIUS_KM.contains(&req.radius_km) {
        return Err(AppError::BadRequest("radius out of range".into()));
    }

    let circle = circle(lat, lng, req.radius_km);
    let places = state.places.query(
        sector,
        brand.as_deref(),
        Bbox::around(lat, lng, req.radius_km + PLACES_MARGIN_KM),
    );
    let wait = if req.prefetch {
        Duration::ZERO
    } else {
        GRID_WAIT
    };
    let (fields, pending, error) = match state
        .locatan
        .fetch(&circle.points, LOCATAN_FIELDS, wait)
        .await
    {
        Ok(f) => (f.fields, f.pending, None),
        Err(e) => (vec![None; circle.points.len()], false, Some(e.to_string())),
    };

    let cells = circle
        .points
        .iter()
        .zip(&fields)
        .zip(&circle.cells)
        // While downloading, only cells with real data: the rest come in the next request.
        .filter(|((_, f), _)| f.is_some() || !pending)
        .map(|((&(la, ln), f), &(row, col))| {
            let s = scoring::score_point(la, ln, f.as_ref(), sector, places.as_deref());
            GridCell {
                row,
                col,
                lat: la,
                lng: ln,
                score: s.score,
                flood: s.flood,
                competitors: s.competition.competitors_1km,
                estimated: s.estimated,
            }
        })
        .collect();

    let half = circle.step / 2.0;
    Ok(Json(GridResponse {
        step: circle.step,
        rows: circle.lats.len(),
        cols: circle.lngs.len(),
        bounds: [
            circle.lngs[0] - half,
            circle.lats[0] - half,
            circle.lngs[circle.lngs.len() - 1] + half,
            circle.lats[circle.lats.len() - 1] + half,
        ],
        center: [lng, lat],
        radius_km: req.radius_km,
        cells,
        pending,
        error,
    }))
}

#[derive(Deserialize)]
pub struct PointRequest {
    lat: f64,
    lng: f64,
    sector: String,
    brand: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct PointAnalysis {
    pub lat: f64,
    pub lng: f64,
    pub sector: &'static str,
    #[serde(flatten)]
    pub score: PointScore,
    pub location: LocationMetrics,
    pub financial: Financials,
    pub financial_verdict: Verdict,
    /// Businesses within 2 km, nearest first.
    pub nearby: Vec<Place>,
    pub error: Option<String>,
}

pub async fn point(
    _user: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<PointRequest>,
) -> Result<Json<PointAnalysis>, AppError> {
    let sector = sector_by_id(&req.sector)?;
    let brand = clean_brand(req.brand.as_deref());
    Ok(Json(
        analyze_point(&state, req.lat, req.lng, sector, brand.as_deref()).await?,
    ))
}

/// Score, footfall and base financial model of a point.
pub async fn analyze_point(
    state: &AppState,
    lat: f64,
    lng: f64,
    sector: &'static Sector,
    brand: Option<&str>,
) -> Result<PointAnalysis, AppError> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return Err(AppError::BadRequest("coordinates out of range".into()));
    }
    let around = Bbox::around(
        lat,
        lng,
        NEAREST_SEARCH_KM.max(sector.cannibalization_km + 0.5),
    );
    let places = state.places.query(sector, brand, around);
    let point = [(lat, lng)];
    let (fields, elevation) = tokio::join!(
        state.locatan.fetch(&point, LOCATAN_FIELDS, POINT_WAIT),
        state
            .locatan
            .fetch(&point, ELEVATION_FIELDS, Duration::from_secs(20)),
    );
    let (fields, error) = match fields {
        Ok(mut f) => (f.fields.pop().flatten(), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let elevation_m = elevation
        .ok()
        .and_then(|mut f| f.fields.pop().flatten())
        .and_then(|f| ok_value(&f["elevation_m"]));

    let score = scoring::score_point(lat, lng, fields.as_ref(), sector, places.as_deref());
    let location = footfall::location_metrics(
        lat,
        lng,
        &state.footfall,
        fields.as_ref(),
        elevation_m,
        places.as_deref(),
    );
    let financial = financial::estimate(&financial::FinancialInputs {
        sector: sector.id,
        income_per_capita: score.income.value.unwrap_or(0.0),
        municipal_density_km2: score.density.value.unwrap_or(0.0),
        municipality_population: location.municipality_population.or(score.population.value),
        price_m2: score.price_m2.value,
        rent_m2_month: score.rent_m2_month.value,
        competitors_1km: score.competition.competitors_1km,
        flood: score.flood,
        location: &location,
    });
    let financial_verdict = financial::verdict(
        financial.roi_annual_pct,
        location.difficult_access,
        score.flood,
    );

    let mut nearby: Vec<(f64, Place)> = places
        .unwrap_or_default()
        .into_iter()
        .map(|p| (distance_km(lat, lng, p.lat, p.lng), p))
        .filter(|(d, _)| *d <= NEARBY_KM)
        .collect();
    nearby.sort_by(|a, b| a.0.total_cmp(&b.0));

    Ok(PointAnalysis {
        lat,
        lng,
        sector: sector.id,
        score,
        location,
        financial,
        financial_verdict,
        nearby: nearby.into_iter().take(40).map(|(_, p)| p).collect(),
        error,
    })
}

fn ok_value(field: &Value) -> Option<f64> {
    (field["status"].as_str() == Some("ok"))
        .then(|| field["value"].as_f64())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_is_bounded_and_aligned() {
        for radius in [1.0, 5.0, 10.0] {
            let c = circle(41.614, 0.6247, radius);
            assert!(c.lats.len() <= 11 && c.lngs.len() <= 12, "{radius} km");
            let k = c.lats[0] / c.step - 0.5;
            assert!((k - k.round()).abs() < 1e-6);
            assert!(!c.points.is_empty() && c.points.len() == c.cells.len());
        }
        // A nearby centre shares cells with the first one.
        let a = circle(41.614, 0.6247, 5.0);
        let b = circle(41.62, 0.63, 5.0);
        assert!(b.points.iter().any(|p| a.points.contains(p)));
    }
}
