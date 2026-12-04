//! Viability score (0-100) of opening a business at a point. It is the app's own score, built
//! from five sourced factors weighted per sector:
//!  1. average income (Locatan · INE ADRH),
//!  2. population, density and commercial activity (Locatan · Idescat, OSM POIs),
//!  3. price per m² (Locatan · Registradores),
//!  4. flood risk (Locatan · MITECO SNCZI T10/T100/T500),
//!  5. competition and cannibalization (OpenStreetMap).
//!
//! Socioeconomic gaps are filled from `reference.rs` and flagged `estimated`.

use serde::Serialize;
use serde_json::Value;

use crate::{
    domain::reference::{self, distance_km, REFERENCE_SOURCE},
    domain::sectors::Sector,
    sources::places::{self, Place, PlaceKind},
};

pub const LOCATAN_FIELDS: &[&str] = &[
    "net_income_per_capita_eur",
    "population",
    "population_density_km2",
    "sale_price_mean_eur_m2",
    "rent_est_eur_m2_month",
    "poi_count_1km",
    "flood_depth_10y_m",
    "flood_depth_100y_m",
    "flood_depth_500y_m",
];

pub const COMPETITION_RADIUS_KM: f64 = 1.0;
const VERDICT_OPTIMAL: u8 = 58;
const VERDICT_NEUTRAL: u8 = 42;
/// Floor for the usual number of competitors, so one competitor in a quiet area is not infinite.
const MIN_EXPECTED_COMPETITORS: f64 = 0.5;
/// POIs within 1 km from which an area counts as fully active.
const FULL_ACTIVITY_POI: f64 = 40.0;
/// Largest penalty for an area with no activity in a footfall-dependent sector.
const NO_ACTIVITY_PENALTY: f64 = 0.55;

/// Score multiplier for commercial activity: 1 with ≥ 40 POIs within 1 km, down to
/// 1 − 0.55 × footfall with none. Unknown activity is not penalized.
fn demand_multiplier(poi: Option<f64>, footfall: f64) -> f64 {
    let Some(n) = poi else { return 1.0 };
    let activity = clamp01((1.0 + n.max(0.0)).log10() / (1.0 + FULL_ACTIVITY_POI).log10());
    1.0 - NO_ACTIVITY_PENALTY * footfall * (1.0 - activity)
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum FloodLevel {
    T10,
    T100,
    T500,
    None,
    Unknown,
}

impl FloodLevel {
    fn factor(self) -> f64 {
        match self {
            Self::T10 => 0.0,
            Self::T100 => 0.35,
            Self::T500 => 0.7,
            Self::None => 1.0,
            Self::Unknown => 0.6,
        }
    }

    /// Multiplicative penalty on the final score.
    fn multiplier(self) -> f64 {
        match self {
            Self::T10 => 0.45,
            Self::T100 => 0.7,
            Self::T500 => 0.9,
            Self::None | Self::Unknown => 1.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::T10 => "Flood zone · high probability (T10)",
            Self::T100 => "Flood zone · medium probability (T100)",
            Self::T500 => "Flood zone · low probability (T500)",
            Self::None => "Safe · outside mapped flood zones",
            Self::Unknown => "No flood data",
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Metric {
    pub value: Option<f64>,
    pub source: String,
    pub estimated: bool,
    pub note: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Factor {
    pub key: &'static str,
    pub label: &'static str,
    pub display: String,
    /// 0..1
    pub score: f64,
    pub weight: f64,
    pub source: String,
    pub estimated: bool,
    pub note: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Competition {
    pub competitors_1km: usize,
    /// Usual number of competitors within 1 km for this area's activity.
    pub expected_1km: Option<f64>,
    pub own_1km: usize,
    pub nearest_own_km: Option<f64>,
    pub nearest_own_name: Option<String>,
    pub nearest_competitor_km: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct PointScore {
    pub score: u8,
    pub verdict: &'static str,
    pub flood: FloodLevel,
    pub flood_depths_m: [Option<f64>; 3],
    pub municipality: Option<String>,
    pub income: Metric,
    pub population: Metric,
    pub density: Metric,
    pub poi_count_1km: Metric,
    pub price_m2: Metric,
    pub rent_m2_month: Metric,
    pub competition: Competition,
    pub factors: Vec<Factor>,
    pub estimated: bool,
}

fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

fn ok_number(fields: Option<&Value>, key: &str) -> Option<f64> {
    let f = &fields?[key];
    (f["status"].as_str() == Some("ok")).then(|| f["value"].as_f64())?
}

fn locatan_source(fields: Option<&Value>, key: &str) -> String {
    let f = fields.map(|v| &v[key]);
    let source = f.and_then(|f| f["attribution"].as_str().or(f["source"].as_str()));
    let vintage = f.and_then(|f| f["dataset_vintage"].as_str());
    match (source, vintage) {
        (Some(s), Some(v)) => format!("Locatan · {s} ({v})"),
        (Some(s), None) => format!("Locatan · {s}"),
        _ => "Locatan".into(),
    }
}

fn locatan_metric(fields: Option<&Value>, key: &str) -> Metric {
    Metric {
        value: ok_number(fields, key),
        source: locatan_source(fields, key),
        estimated: false,
        note: None,
    }
}

fn or_reference(m: Metric, fallback: f64, municipality: &str) -> Metric {
    if m.value.is_some() {
        return m;
    }
    Metric {
        value: Some(fallback),
        source: REFERENCE_SOURCE.into(),
        estimated: true,
        note: Some(format!(
            "No Locatan value here; reference value for {municipality}"
        )),
    }
}

/// Locatan reports the municipality in the population notes: "municipi Lleida (unit 710), …".
fn municipality(fields: Option<&Value>) -> Option<String> {
    let notes = fields?["population"]["notes"].as_str()?;
    let rest = notes.strip_prefix("municipi ")?;
    Some(rest.split(" (unit").next()?.trim().to_string())
}

/// The most frequent flood scenario that reaches the point.
pub fn flood_level(fields: Option<&Value>) -> (FloodLevel, [Option<f64>; 3]) {
    let Some(f) = fields else {
        return (FloodLevel::Unknown, [None; 3]);
    };
    let keys = [
        "flood_depth_10y_m",
        "flood_depth_100y_m",
        "flood_depth_500y_m",
    ];
    let depths = keys.map(|k| ok_number(Some(f), k).filter(|d| *d > 0.0));
    let answered = keys
        .iter()
        .all(|k| matches!(f[*k]["status"].as_str(), Some("ok" | "absent")));
    let level = match depths {
        [Some(_), _, _] => FloodLevel::T10,
        [_, Some(_), _] => FloodLevel::T100,
        [_, _, Some(_)] => FloodLevel::T500,
        _ if answered => FloodLevel::None,
        _ => FloodLevel::Unknown,
    };
    (level, depths)
}

fn competition(lat: f64, lng: f64, places: &[Place]) -> Competition {
    let mut c = Competition::default();
    for p in places {
        let d = distance_km(lat, lng, p.lat, p.lng);
        match p.kind {
            PlaceKind::Own => {
                c.own_1km += usize::from(d <= COMPETITION_RADIUS_KM);
                if c.nearest_own_km.is_none_or(|n| d < n) {
                    c.nearest_own_km = Some(d);
                    c.nearest_own_name = p.name.clone().or_else(|| p.brand.clone());
                }
            }
            PlaceKind::Competitor => {
                c.competitors_1km += usize::from(d <= COMPETITION_RADIUS_KM);
                if c.nearest_competitor_km.is_none_or(|n| d < n) {
                    c.nearest_competitor_km = Some(d);
                }
            }
        }
    }
    c
}

/// Thousands separator: 14968 → "14,968".
pub fn thousands(v: f64) -> String {
    let n = v.round() as i64;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        out.insert(0, '-');
    }
    out
}

/// Scores a point. `fields` are its Locatan fields (None if unavailable) and `places` the own
/// locations and competitors around it (None if unknown).
pub fn score_point(
    lat: f64,
    lng: f64,
    fields: Option<&Value>,
    sector: &Sector,
    places: Option<&[Place]>,
) -> PointScore {
    let (reference, _) = reference::nearest(lat, lng);
    let w = sector.weights;

    let income = or_reference(
        locatan_metric(fields, "net_income_per_capita_eur"),
        reference.income_eur as f64,
        reference.name,
    );
    let income_value = income.value.unwrap_or(0.0);
    let f_income = clamp01((income_value - 10_000.0) / 12_000.0);

    let population = or_reference(
        locatan_metric(fields, "population"),
        reference.population as f64,
        reference.name,
    );
    let density = or_reference(
        locatan_metric(fields, "population_density_km2"),
        reference.population as f64 / reference.area_km2,
        reference.name,
    );
    let poi = locatan_metric(fields, "poi_count_1km");
    let density_score = clamp01((density.value.unwrap_or(1.0).max(1.0).log10() - 1.7) / 2.0);
    let f_population = match poi.value {
        Some(n) => 0.5 * density_score + 0.5 * clamp01((1.0 + n).log10() / 201f64.log10()),
        None => density_score,
    };

    let price_m2 = or_reference(
        locatan_metric(fields, "sale_price_mean_eur_m2"),
        reference.price_m2_eur as f64,
        reference.name,
    );
    let rent = locatan_metric(fields, "rent_est_eur_m2_month");
    let f_price = clamp01((4_000.0 - price_m2.value.unwrap_or(4_000.0)) / 3_200.0);

    let (flood, depths) = flood_level(fields);

    // Market gap: competitors relative to what is usual for the area's activity.
    // ratio 0 → 1, 1 → 0.5, 2 → 0.26.
    let mut comp = places.map_or_else(Competition::default, |p| competition(lat, lng, p));
    let expected = poi
        .value
        .map(|n| (n * sector.competitors_per_poi).max(MIN_EXPECTED_COMPETITORS));
    comp.expected_1km = expected;
    let ratio = comp.competitors_1km as f64 / expected.unwrap_or(sector.saturation);
    let cannibalization = match comp.nearest_own_km {
        Some(d) if d < sector.cannibalization_km => 0.25 + 0.75 * (d / sector.cannibalization_km),
        _ => 1.0,
    };
    let f_comp = if places.is_some() {
        cannibalization / (1.0 + ratio.powf(1.5))
    } else {
        0.6
    };

    let raw = w.income * f_income
        + w.population * f_population
        + w.price * f_price
        + w.flood * flood.factor()
        + w.competition * f_comp;
    let demand = demand_multiplier(poi.value, sector.footfall);
    let score = (100.0 * raw * flood.multiplier() * demand)
        .round()
        .clamp(0.0, 100.0) as u8;
    let verdict = match score {
        VERDICT_OPTIMAL..=100 => "Optimal area",
        VERDICT_NEUTRAL..VERDICT_OPTIMAL => "Neutral area",
        _ => "Poor area",
    };

    let comp_display = if places.is_none() {
        "No business data for this area".to_string()
    } else {
        let own = match comp.nearest_own_km {
            Some(d) => format!("own location {d:.1} km away"),
            None => "no own locations in the area".into(),
        };
        let usual = expected
            .map(|e| format!(" (usual for this activity ≈ {})", e.round().max(1.0) as i64))
            .unwrap_or_default();
        format!(
            "{} competitors within 1 km{usual} · {own}",
            comp.competitors_1km
        )
    };
    let comp_note = if places.is_none() {
        None
    } else if cannibalization < 1.0 {
        Some(format!(
            "Own location closer than {:.1} km: cannibalization risk",
            sector.cannibalization_km
        ))
    } else if expected.is_some() && ratio <= 0.6 {
        Some("Under-served market: fewer competitors than usual for this activity".into())
    } else if expected.is_some() && ratio >= 1.5 {
        Some("Saturated market: more competitors than usual for this activity".into())
    } else {
        None
    };

    let factors = vec![
        Factor {
            key: "income",
            label: "Average income",
            display: format!("€{} per person per year", thousands(income_value)),
            score: f_income,
            weight: w.income,
            source: income.source.clone(),
            estimated: income.estimated,
            note: income.note.clone(),
        },
        Factor {
            key: "population",
            label: "Population and density",
            display: format!(
                "{} residents · {} per km²{}",
                thousands(population.value.unwrap_or(0.0)),
                thousands(density.value.unwrap_or(0.0)),
                poi.value
                    .map(|n| format!(" · {} POIs within 1 km", n as i64))
                    .unwrap_or_default()
            ),
            score: f_population,
            weight: w.population,
            source: population.source.clone(),
            estimated: population.estimated || density.estimated,
            note: population.note.clone().or_else(|| {
                (demand < 0.85)
                    .then(|| format!("Little commercial activity nearby: total score ×{demand:.2}"))
            }),
        },
        Factor {
            key: "price",
            label: "Price per m²",
            display: format!("€{}/m²", thousands(price_m2.value.unwrap_or(0.0))),
            score: f_price,
            weight: w.price,
            source: price_m2.source.clone(),
            estimated: price_m2.estimated,
            note: price_m2.note.clone().or_else(|| {
                Some("Average registered home sale price (indicative for retail premises)".into())
            }),
        },
        Factor {
            key: "flood",
            label: "Flood risk",
            display: flood.label().into(),
            score: flood.factor(),
            weight: w.flood,
            source: locatan_source(fields, "flood_depth_100y_m"),
            estimated: false,
            note: (flood.multiplier() < 1.0)
                .then(|| format!("Penalizes the total score ×{:.2}", flood.multiplier())),
        },
        Factor {
            key: "competition",
            label: "Competition and cannibalization",
            display: comp_display,
            score: f_comp,
            weight: w.competition,
            source: places::SOURCE.into(),
            estimated: false,
            note: comp_note,
        },
    ];

    PointScore {
        score,
        verdict,
        flood,
        flood_depths_m: depths,
        municipality: municipality(fields).or_else(|| Some(reference.name.to_string())),
        estimated: factors.iter().any(|f| f.estimated),
        income,
        population,
        density,
        poi_count_1km: poi,
        price_m2,
        rent_m2_month: rent,
        competition: comp,
        factors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::sectors::by_id;
    use serde_json::json;

    fn fields(flood100: Option<f64>) -> Value {
        let ok = |v: f64| json!({ "value": v, "status": "ok", "attribution": "ine·adrh", "dataset_vintage": "2023" });
        let absent = json!({ "value": null, "status": "absent" });
        json!({
            "net_income_per_capita_eur": ok(18_000.0),
            "population": { "value": 146266.0, "status": "ok", "notes": "municipi Lleida (unit 710), metric population" },
            "population_density_km2": ok(690.0),
            "sale_price_mean_eur_m2": ok(1564.0),
            "rent_est_eur_m2_month": ok(7.0),
            "poi_count_1km": ok(150.0),
            "flood_depth_10y_m": absent,
            "flood_depth_100y_m": flood100.map(ok).unwrap_or(absent.clone()),
            "flood_depth_500y_m": absent,
        })
    }

    fn place(lat: f64, lng: f64, kind: PlaceKind) -> Place {
        Place {
            osm_id: "n/1".into(),
            lat,
            lng,
            name: Some("X".into()),
            brand: None,
            kind,
            category: None,
        }
    }

    fn competitors(n: usize) -> Vec<Place> {
        (0..n)
            .map(|i| {
                place(
                    41.61 + (i % 10) as f64 * 0.0004,
                    0.62 + (i / 10) as f64 * 0.0004,
                    PlaceKind::Competitor,
                )
            })
            .collect()
    }

    #[test]
    fn flood_penalizes_score() {
        let s = by_id("supermercados").unwrap();
        let dry = score_point(41.61, 0.62, Some(&fields(None)), s, Some(&[]));
        let wet = score_point(41.61, 0.62, Some(&fields(Some(1.2))), s, Some(&[]));
        assert_eq!(dry.flood, FloodLevel::None);
        assert_eq!(wet.flood, FloodLevel::T100);
        assert!(wet.score + 20 < dry.score, "{} vs {}", wet.score, dry.score);
        assert_eq!(dry.municipality.as_deref(), Some("Lleida"));
        assert!(!dry.estimated);
    }

    #[test]
    fn own_locations_cannibalize() {
        let s = by_id("supermercados").unwrap();
        let f = fields(None);
        let alone = score_point(41.61, 0.62, Some(&f), s, Some(&[]));
        let own = [place(41.611, 0.62, PlaceKind::Own)];
        let near_own = score_point(41.61, 0.62, Some(&f), s, Some(&own));
        assert!(near_own.score < alone.score);
        assert!(near_own.competition.nearest_own_km.unwrap() < 0.2);
    }

    #[test]
    fn competition_is_relative_to_the_market() {
        let s = by_id("supermercados").unwrap();
        let f = fields(None); // 150 POIs: ~22 supermarkets is usual
        let under = score_point(41.61, 0.62, Some(&f), s, Some(&competitors(5)));
        let usual = score_point(41.61, 0.62, Some(&f), s, Some(&competitors(22)));
        let saturated = score_point(41.61, 0.62, Some(&f), s, Some(&competitors(60)));
        assert!(under.score > usual.score && usual.score > saturated.score);
        assert!((usual.competition.expected_1km.unwrap() - 150.0 * 0.145).abs() < 1e-9);
        let note = |r: &PointScore| r.factors[4].note.clone().unwrap();
        assert!(note(&under).starts_with("Under-served"));
        assert!(note(&saturated).starts_with("Saturated"));
    }

    #[test]
    fn missing_data_uses_flagged_reference_values() {
        let s = by_id("cafeterias").unwrap();
        let r = score_point(41.6176, 0.62, None, s, None);
        assert!(r.estimated);
        assert_eq!(r.flood, FloodLevel::Unknown);
        assert_eq!(r.income.value, Some(14_800.0));
        assert_eq!(r.factors[4].score, 0.6);
    }

    #[test]
    fn empty_areas_are_penalized() {
        assert_eq!(demand_multiplier(None, 1.0), 1.0);
        assert!((demand_multiplier(Some(0.0), 1.0) - 0.45).abs() < 1e-9);
        assert!((demand_multiplier(Some(40.0), 1.0) - 1.0).abs() < 1e-9);
        assert_eq!(demand_multiplier(Some(0.0), 0.0), 1.0);
    }

    #[test]
    fn thousands_separator() {
        assert_eq!(thousands(14968.0), "14,968");
        assert_eq!(thousands(690.27), "690");
        assert_eq!(thousands(-1_660_000.0), "-1,660,000");
    }
}
