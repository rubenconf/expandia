import type mapboxgl from "mapbox-gl";

import { inRing, type Ring } from "../lib/geo";
import { STREETS_SOURCE } from "../lib/water";

type Places = GeoJSON.FeatureCollection<GeoJSON.Point>;

/** A business whose point falls outside every footprint is matched to a building this close. */
const NEAR_BUILDING_M = 20;

function outerRings(g: GeoJSON.Geometry): Ring[] {
  if (g.type === "Polygon") return [g.coordinates[0]];
  if (g.type === "MultiPolygon") return g.coordinates.map((p) => p[0]);
  return [];
}

/**
 * The Mapbox Streets building that contains each business in view (own brand wins when a building
 * has several), as footprints carrying the business properties, plus the matched business ids.
 */
export function matchBuildings(map: mapboxgl.Map, places: Places): { buildings: GeoJSON.FeatureCollection; matched: string[] } {
  const b = map.getBounds()!;
  const inView = (x: number, y: number) => x >= b.getWest() && x <= b.getEast() && y >= b.getSouth() && y <= b.getNorth();
  const points = places.features.filter((f) => inView(...(f.geometry.coordinates as [number, number])));
  if (!points.length) return { buildings: { type: "FeatureCollection", features: [] }, matched: [] };

  const footprints = map
    .querySourceFeatures(STREETS_SOURCE, { sourceLayer: "building", filter: ["==", ["get", "extrude"], "true"] })
    .map((f) => {
      const rings = outerRings(f.geometry);
      const xs = rings.flat().map((p) => p[0]);
      const ys = rings.flat().map((p) => p[1]);
      if (!xs.length) return null;
      const box = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
      const center = [xs.reduce((a, v) => a + v, 0) / xs.length, ys.reduce((a, v) => a + v, 0) / ys.length];
      return { f, rings, box, center };
    })
    .filter((x): x is NonNullable<typeof x> => !!x && x.box[2] >= b.getWest() && x.box[0] <= b.getEast() && x.box[3] >= b.getSouth() && x.box[1] <= b.getNorth());

  const byBuilding = new Map<number, GeoJSON.Feature<GeoJSON.Point>>();
  const matched: string[] = [];
  for (const p of points) {
    const [x, y] = p.geometry.coordinates;
    const mLng = 111_320 * Math.cos((y * Math.PI) / 180);
    let hit = footprints.findIndex(
      ({ rings, box }) => x >= box[0] && x <= box[2] && y >= box[1] && y <= box[3] && rings.some((r) => inRing(x, y, r)),
    );
    if (hit < 0) {
      let best = NEAR_BUILDING_M;
      footprints.forEach(({ center }, i) => {
        const d = Math.hypot((center[0] - x) * mLng, (center[1] - y) * 111_320);
        if (d < best) [best, hit] = [d, i];
      });
    }
    if (hit < 0) continue;
    const prev = byBuilding.get(hit);
    if (!prev || (prev.properties?.kind !== "own" && p.properties?.kind === "own")) byBuilding.set(hit, p);
    matched.push(String(p.properties?.osm_id));
  }

  const features: GeoJSON.Feature[] = [...byBuilding].map(([i, place]) => {
    const { geometry, properties } = footprints[i].f;
    return {
      type: "Feature",
      geometry,
      properties: {
        ...place.properties,
        height: Number(properties?.height) || 6,
        min_height: Number(properties?.min_height) || 0,
      },
    };
  });
  return { buildings: { type: "FeatureCollection", features }, matched };
}
