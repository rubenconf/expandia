//! "Where should I open…?" search: scores the heatmap grid over the requested area, keeps active
//! cells outside the T10 flood zone and fully analyzes the best ones, spread apart.

use std::time::Duration;

use super::expansion::{analyze_point, circle, PointAnalysis};
use crate::{
    domain::intent::Town,
    domain::reference,
    domain::scoring::{self, FloodLevel, LOCATAN_FIELDS},
    domain::sectors::Sector,
    error::AppError,
    sources::places::Bbox,
    AppState,
};

/// Longest wait for cells that are not cached yet.
const SEARCH_WAIT: Duration = Duration::from_secs(20);
/// Cells shortlisted for the full analysis, and candidates returned.
const SHORTLIST: usize = 6;
const MAX_CANDIDATES: usize = 3;
/// Cells with fewer POIs within 1 km are not a business location.
const MIN_POIS_1KM: f64 = 5.0;

pub struct SearchResult {
    /// Best first: base verdict, then ROI, then viability score.
    pub candidates: Vec<PointAnalysis>,
    pub cells_scored: usize,
    /// Cells still downloading: asking again later can find more.
    pub cells_pending: usize,
}

/// Scores the area and fully analyzes the best cells, spread apart. With a named `town`, cells
/// inside that municipality go first (the circle can spill into neighbouring towns).
pub async fn find_candidates(
    state: &AppState,
    (lat, lng, radius): (f64, f64, f64),
    sector: &'static Sector,
    brand: Option<&str>,
    town: Option<&Town>,
) -> Result<SearchResult, AppError> {
    let circle = circle(lat, lng, radius);
    let places = state
        .places
        .query(sector, brand, Bbox::around(lat, lng, radius + 2.0));
    let fields = state
        .locatan
        .fetch(&circle.points, LOCATAN_FIELDS, SEARCH_WAIT)
        .await
        .map_err(|e| AppError::Unavailable(format!("location data unavailable: {e}")))?
        .fields;

    let mut scored: Vec<(f64, f64, u8, bool)> = Vec::new();
    let mut pending = 0;
    for (&(la, ln), f) in circle.points.iter().zip(&fields) {
        let Some(f) = f else {
            pending += 1;
            continue;
        };
        let s = scoring::score_point(la, ln, Some(f), sector, places.as_deref());
        let active =
            !s.poi_count_1km.estimated && s.poi_count_1km.value.is_some_and(|v| v >= MIN_POIS_1KM);
        if active && s.flood != FloodLevel::T10 {
            let inside = match (town, s.municipality.as_deref()) {
                (Some(t), Some(m)) => t.is_named(m),
                _ => true,
            };
            scored.push((la, ln, s.score, inside));
        }
    }
    if scored.iter().any(|c| c.3) {
        scored.retain(|c| c.3);
    }
    let cells_scored = scored.len();
    scored.sort_by_key(|c| std::cmp::Reverse(c.2));

    // At least a third of the radius apart: different parts of town.
    let spacing = (radius / 3.0).max(0.7);
    let mut shortlist: Vec<(f64, f64)> = Vec::new();
    for &(la, ln, _, _) in &scored {
        if shortlist
            .iter()
            .all(|&(a, b)| reference::distance_km(la, ln, a, b) >= spacing)
        {
            shortlist.push((la, ln));
            if shortlist.len() == SHORTLIST {
                break;
            }
        }
    }
    let mut tasks = tokio::task::JoinSet::new();
    for (la, ln) in shortlist {
        let state = state.clone();
        let brand = brand.map(str::to_string);
        tasks.spawn(async move { analyze_point(&state, la, ln, sector, brand.as_deref()).await });
    }
    let mut candidates = Vec::new();
    while let Some(r) = tasks.join_next().await {
        if let Ok(Ok(p)) = r {
            if !p.location.difficult_access && p.location.footfall_index > 0 {
                candidates.push(p);
            }
        }
    }
    candidates.sort_by(|a, b| {
        b.financial_verdict
            .cmp(&a.financial_verdict)
            .then(
                b.financial
                    .roi_annual_pct
                    .total_cmp(&a.financial.roi_annual_pct),
            )
            .then(b.score.score.cmp(&a.score.score))
    });
    candidates.truncate(MAX_CANDIDATES);
    Ok(SearchResult {
        candidates,
        cells_scored,
        cells_pending: pending,
    })
}
