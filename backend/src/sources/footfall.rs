//! Loads the OpenStreetMap traffic generators of Catalonia (`data/footfall_catalonia.json`).

use std::path::Path;

use serde_json::Value;

use crate::domain::footfall::FootfallIndex;

/// The file holds a flat `[lat×1e5, lng×1e5, type, …]` array.
pub fn load(path: &Path) -> FootfallIndex {
    let raw = std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let v: Value = serde_json::from_slice(&raw).expect("invalid footfall file");
    let flat = v["points"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let points = flat.as_chunks::<3>().0.iter().filter_map(|c| {
        let (la, ln, t) = (c[0].as_i64()?, c[1].as_i64()?, c[2].as_u64()?);
        Some((la as f64 / 1e5, ln as f64 / 1e5, t as u8))
    });
    let index = FootfallIndex::new(points);
    tracing::info!("Footfall index: {} points", flat.len() / 3);
    index
}
