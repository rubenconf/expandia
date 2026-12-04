import { useEffect } from "react";
import type mapboxgl from "mapbox-gl";

import { API_URL } from "../api";
import { FLOOD_SCENARIOS, FLOOD_TILE_SIZE, floodTileUrl } from "../lib/flood";
import { belowBuildings } from "./style";

const FLOOD_OPACITY = 0.6;
const PINS = "search-pins";

/**
 * Official MITECO flood zones. `level` goes from 0 (normal channel) to 3: T10 shows from 0 to 1,
 * T100 from 1 to 2 and T500 from 2 to 3, fading in between.
 */
export function useFloodLayer(map: mapboxgl.Map | null, on: boolean, level: number, tokenReady: boolean) {
  useEffect(() => {
    if (!map || !tokenReady) return;
    FLOOD_SCENARIOS.forEach((s, i) => {
      const id = `flood-${s.id}`;
      if (on && !map.getLayer(id)) {
        map.addSource(id, { type: "raster", tiles: [floodTileUrl(API_URL, s.id)], tileSize: FLOOD_TILE_SIZE });
        map.addLayer(
          { id, type: "raster", source: id, slot: "middle", paint: { "raster-opacity": 0, "raster-opacity-transition": { duration: 0, delay: 0 } } },
          belowBuildings(map),
        );
      }
      if (map.getLayer(id)) {
        const weight = Math.max(0, Math.min(1, level - i));
        map.setPaintProperty(id, "raster-opacity", on ? weight * FLOOD_OPACITY : 0);
      }
    });
  }, [map, on, level, tokenReady]);
}

/** Numbered pins of the advisor's search candidates (option 1 larger). */
export function useSearchPins(map: mapboxgl.Map | null, pins: { lat: number; lng: number }[]) {
  const key = pins.map((p) => `${p.lat},${p.lng}`).join(";");
  useEffect(() => {
    if (!map) return;
    const data: GeoJSON.FeatureCollection = {
      type: "FeatureCollection",
      features: pins.map((c, i) => ({
        type: "Feature",
        geometry: { type: "Point", coordinates: [c.lng, c.lat] },
        properties: { n: i + 1 },
      })),
    };
    const src = map.getSource(PINS) as mapboxgl.GeoJSONSource | undefined;
    if (src) return void src.setData(data);
    const first: mapboxgl.ExpressionSpecification = ["==", ["get", "n"], 1];
    map.addSource(PINS, { type: "geojson", data });
    map.addLayer({
      id: PINS,
      type: "circle",
      source: PINS,
      slot: "top",
      paint: {
        "circle-radius": ["case", first, 14, 11],
        "circle-color": "#ffffff",
        "circle-stroke-color": "#6366f1",
        "circle-stroke-width": ["case", first, 4, 2.5],
        "circle-emissive-strength": 1,
      },
    });
    map.addLayer({
      id: `${PINS}-label`,
      type: "symbol",
      source: PINS,
      slot: "top",
      layout: {
        "text-field": ["to-string", ["get", "n"]],
        "text-size": 12,
        "text-font": ["DIN Pro Bold", "Arial Unicode MS Bold"],
        "text-allow-overlap": true,
        "text-ignore-placement": true,
      },
      paint: { "text-color": "#111827", "text-emissive-strength": 1 },
    });
    // `key` stands for `pins`, which is a new array on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [map, key]);
}
