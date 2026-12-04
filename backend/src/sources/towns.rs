//! Gazetteer of searchable towns: the reference municipalities plus every Catalan city, town and
//! village from OpenStreetMap (`data/towns_catalonia.json`).

use std::sync::OnceLock;

use crate::domain::{intent::Town, reference};

/// Every searchable town: the reference table (always matched) and the OSM gazetteer.
pub fn all() -> &'static [Town] {
    static TOWNS: OnceLock<Vec<Town>> = OnceLock::new();
    TOWNS.get_or_init(|| {
        let mut out: Vec<Town> = reference::MUNICIPALITIES
            .iter()
            .map(|m| Town::new(m.name, m.lat, m.lng, Some(m.population), false))
            .collect();
        let dir = crate::config::var("DATA_DIR").unwrap_or_else(|| "data".into());
        let parsed = std::fs::read_to_string(format!("{dir}/towns_catalonia.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
        let Some(rows) = parsed.as_ref().and_then(|v| v["towns"].as_array()) else {
            tracing::warn!("Town gazetteer missing: only the reference towns are searchable");
            return out;
        };
        for r in rows {
            let (Some(name), Some(lat), Some(lng)) = (r[0].as_str(), r[1].as_f64(), r[2].as_f64())
            else {
                continue;
            };
            if !out.iter().any(|t| t.is_named(name)) {
                out.push(Town::new(
                    name,
                    lat,
                    lng,
                    r[3].as_u64().map(|p| p as u32),
                    true,
                ));
            }
        }
        out
    })
}
