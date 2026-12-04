//! Businesses of each sector in Catalonia, from a precomputed OpenStreetMap extract
//! (`data/places_catalonia.json`, an OpenStreetMap extract). Queried in memory.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::{domain::sectors::Sector, error::AppError};

pub const SOURCE: &str =
    "OpenStreetMap (Geofabrik Catalonia extract) · © OpenStreetMap contributors, ODbL";
/// Largest bbox side (degrees) a client may request.
const MAX_SPAN_DEG: f64 = 4.0;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PlaceKind {
    Own,
    Competitor,
}

#[derive(Serialize, Clone, Debug)]
pub struct Place {
    pub osm_id: String,
    pub lat: f64,
    pub lng: f64,
    pub name: Option<String>,
    pub brand: Option<String>,
    pub kind: PlaceKind,
    pub category: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Bbox {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Bbox {
    pub fn around(lat: f64, lng: f64, km: f64) -> Self {
        let dlat = km / 111.0;
        let dlng = km / (111.0 * lat.to_radians().cos().max(0.2));
        Self {
            west: lng - dlng,
            south: lat - dlat,
            east: lng + dlng,
            north: lat + dlat,
        }
    }

    /// Parses "west,south,east,north".
    pub fn parse(s: &str) -> Result<Self, AppError> {
        let v: Vec<f64> = s
            .split(',')
            .map(|p| p.trim().parse())
            .collect::<Result<_, _>>()
            .map_err(|_| AppError::BadRequest("bbox must be west,south,east,north".into()))?;
        let [west, south, east, north] = v[..] else {
            return Err(AppError::BadRequest(
                "bbox must be west,south,east,north".into(),
            ));
        };
        let valid = (-180.0..=180.0).contains(&west)
            && (-180.0..=180.0).contains(&east)
            && (-90.0..=90.0).contains(&south)
            && (-90.0..=90.0).contains(&north)
            && east > west
            && north > south;
        if !valid {
            return Err(AppError::BadRequest("bbox out of range".into()));
        }
        if east - west > MAX_SPAN_DEG || north - south > MAX_SPAN_DEG {
            return Err(AppError::BadRequest("area too large: zoom in".into()));
        }
        Ok(Self {
            west,
            south,
            east,
            north,
        })
    }

    fn contains(&self, lat: f64, lng: f64) -> bool {
        (self.south..=self.north).contains(&lat) && (self.west..=self.east).contains(&lng)
    }

    fn intersects(&self, o: &Bbox) -> bool {
        self.west < o.east && self.east > o.west && self.south < o.north && self.north > o.south
    }
}

struct Entry {
    lat: f64,
    lng: f64,
    tag: (String, String),
    name: Option<String>,
    brand: Option<String>,
    osm_id: String,
}

pub struct PlaceIndex {
    entries: Vec<Entry>,
    bounds: Bbox,
}

impl PlaceIndex {
    /// Rows are `[lat, lng, "key=value", name, brand, osm_id]`.
    pub fn load(path: &Path) -> Self {
        let raw =
            std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let v: Value = serde_json::from_slice(&raw).expect("invalid places file");
        let text = |x: &Value| x.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let entries: Vec<Entry> = v["places"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let (k, val) = p[2].as_str()?.split_once('=')?;
                Some(Entry {
                    lat: p[0].as_f64()?,
                    lng: p[1].as_f64()?,
                    tag: (k.into(), val.into()),
                    name: text(&p[3]),
                    brand: text(&p[4]),
                    osm_id: p[5].as_str().unwrap_or_default().into(),
                })
            })
            .collect();
        let bounds = Bbox {
            west: entries.iter().map(|e| e.lng).fold(f64::MAX, f64::min),
            south: entries.iter().map(|e| e.lat).fold(f64::MAX, f64::min),
            east: entries.iter().map(|e| e.lng).fold(f64::MIN, f64::max),
            north: entries.iter().map(|e| e.lat).fold(f64::MIN, f64::max),
        };
        tracing::info!("Business index: {} locations", entries.len());
        Self { entries, bounds }
    }

    pub fn bounds(&self) -> Bbox {
        self.bounds
    }

    /// Own locations (matching `brand`) and competitors of the sector inside `b`.
    /// None when the area is outside the index: competition is then unknown.
    pub fn query(&self, sector: &Sector, brand: Option<&str>, b: Bbox) -> Option<Vec<Place>> {
        if !self.bounds.intersects(&b) {
            return None;
        }
        let brand = brand.map(str::to_lowercase);
        let places = self
            .entries
            .iter()
            .filter(|e| b.contains(e.lat, e.lng))
            .filter_map(|e| {
                let in_sector = sector
                    .osm_tags
                    .iter()
                    .any(|(k, v)| e.tag.0 == *k && e.tag.1 == *v);
                let own = brand.as_deref().is_some_and(|brand| {
                    let has = |s: &Option<String>| {
                        s.as_deref()
                            .is_some_and(|s| s.to_lowercase().contains(brand))
                    };
                    has(&e.brand) || (in_sector && has(&e.name))
                });
                (own || in_sector).then(|| Place {
                    osm_id: e.osm_id.clone(),
                    lat: e.lat,
                    lng: e.lng,
                    name: e.name.clone(),
                    brand: e.brand.clone(),
                    kind: if own {
                        PlaceKind::Own
                    } else {
                        PlaceKind::Competitor
                    },
                    category: category(&e.tag.0, &e.tag.1),
                })
            })
            .collect();
        Some(places)
    }
}

fn category(key: &str, value: &str) -> Option<&'static str> {
    Some(match (key, value) {
        ("shop", "supermarket") => "Supermarket",
        ("shop", "convenience") => "Convenience store",
        ("shop", "car_repair") => "Car repair shop",
        ("shop", "tyres") => "Tyre shop",
        ("shop", "car_parts") => "Car parts",
        ("amenity", "cafe") => "Café",
        ("leisure", "fitness_centre") => "Gym",
        ("leisure", "sports_centre") => "Sports centre",
        ("amenity", "clinic") | ("healthcare", "clinic") => "Clinic",
        ("amenity", "dentist") => "Dental clinic",
        ("shop", "agrarian") => "Agricultural supplies",
        ("shop", "farm") => "Farm shop",
        ("office", "logistics") => "Logistics",
        ("office", "courier") => "Courier",
        ("amenity", "post_depot") => "Postal depot",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::sectors::by_id;

    #[test]
    fn finds_own_locations_and_competitors() {
        let index = PlaceIndex::load(Path::new("data/places_catalonia.json"));
        let lleida = Bbox::around(41.62, 0.62, 8.0);
        let places = index
            .query(by_id("supermercados").unwrap(), Some("Mercadona"), lleida)
            .unwrap();
        assert!(places.iter().filter(|p| p.kind == PlaceKind::Own).count() >= 3);
        assert!(places.iter().any(|p| p.kind == PlaceKind::Competitor));
        assert!(places.iter().all(|p| p.category.is_some()));

        let madrid = Bbox::around(40.4, -3.7, 5.0);
        assert!(index
            .query(by_id("cafeterias").unwrap(), None, madrid)
            .is_none());
    }

    #[test]
    fn bbox_validation() {
        assert!(Bbox::parse("0.5,41.5,0.7,41.7").is_ok());
        assert!(Bbox::parse("0.7,41.5,0.5,41.7").is_err());
        assert!(Bbox::parse("-3,39,2,44").is_err());
        assert!(Bbox::parse("a,b").is_err());
    }
}
