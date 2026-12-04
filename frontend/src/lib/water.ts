/**
 * Water bodies (sea, lakes, reservoirs, wide rivers) from Mapbox Streets, used to keep the
 * viability analysis on land: water is cut out of the heatmap, excluded from the color ranking
 * and cannot be selected as a business location.
 *
 * The polygons come from the loaded vector tiles (`querySourceFeatures`), so an invisible
 * probe layer (`WATER_PROBE_LAYER`) keeps the `water` source-layer loaded at every zoom.
 */
import type mapboxgl from "mapbox-gl";

import { inRing, type Ring } from "./geo";

export const STREETS_SOURCE = "streets";
const WATER_PROBE_LAYER = "water-probe";

/** A polygon: outer ring + holes (islands). */
export type WaterPolygon = { outer: Ring; holes: Ring[]; bbox: [number, number, number, number] };

/** Invisible fill layer that only exists so the `water` tiles get loaded. */
export function addWaterProbe(map: mapboxgl.Map) {
  if (!map.getSource(STREETS_SOURCE)) {
    map.addSource(STREETS_SOURCE, { type: "vector", url: "mapbox://mapbox.mapbox-streets-v8" });
  }
  if (map.getLayer(WATER_PROBE_LAYER)) return;
  map.addLayer({
    id: WATER_PROBE_LAYER,
    type: "fill",
    source: STREETS_SOURCE,
    "source-layer": "water",
    slot: "bottom",
    paint: { "fill-opacity": 0 },
  });
}

function ringBbox(r: Ring): [number, number, number, number] {
  let w = Infinity, s = Infinity, e = -Infinity, n = -Infinity;
  for (const [x, y] of r) {
    if (x < w) w = x;
    if (x > e) e = x;
    if (y < s) s = y;
    if (y > n) n = y;
  }
  return [w, s, e, n];
}

/** Water polygons currently loaded that intersect `bounds` ([w, s, e, n]). */
export function waterPolygons(map: mapboxgl.Map, bounds: [number, number, number, number]): WaterPolygon[] {
  if (!map.getSource(STREETS_SOURCE)) return [];
  const [bw, bs, be, bn] = bounds;
  const out: WaterPolygon[] = [];
  for (const f of map.querySourceFeatures(STREETS_SOURCE, { sourceLayer: "water" })) {
    const g = f.geometry;
    const polys = g.type === "Polygon" ? [g.coordinates] : g.type === "MultiPolygon" ? g.coordinates : [];
    for (const p of polys) {
      if (!p.length) continue;
      const bbox = ringBbox(p[0]);
      if (bbox[2] < bw || bbox[0] > be || bbox[3] < bs || bbox[1] > bn) continue;
      out.push({ outer: p[0], holes: p.slice(1), bbox });
    }
  }
  return out;
}

/** The point is on water (inside a water polygon and not on one of its islands). */
export function isWater(lng: number, lat: number, polys: WaterPolygon[]): boolean {
  return polys.some(
    (p) =>
      lng >= p.bbox[0] &&
      lng <= p.bbox[2] &&
      lat >= p.bbox[1] &&
      lat <= p.bbox[3] &&
      inRing(lng, lat, p.outer) &&
      !p.holes.some((h) => inRing(lng, lat, h)),
  );
}
