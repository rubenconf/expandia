import type mapboxgl from "mapbox-gl";

import { circleBounds } from "../lib/heatmap";
import { STREETS_SOURCE } from "../lib/water";

/** Buildings, business names and colored footprints appear from this zoom. */
export const STREET_ZOOM = 14;
const BUILDINGS_LAYER = "buildings-3d";
export const OWN_COLOR = "#10b981";
export const COMPETITOR_COLOR = "#f97316";

/** The widest radius: all of Catalonia. */
export const CATALONIA_KM = 140;
export const CATALONIA_BOUNDS: [[number, number], [number, number]] = [
  [0.15, 40.5],
  [3.35, 42.9],
];
export const RADII = [CATALONIA_KM, 10, 5, 1];
/** Wider radii show comarques coloured by competition instead of the heatmap. */
export const HEAT_MAX_RADIUS_KM = 5;
export const HEAT_RADII = RADII.filter((r) => r <= HEAT_MAX_RADIUS_KM);
export const CIRCLE_PADDING = { top: 90, bottom: 40, left: 120, right: 40 };

/** Inserts a layer under the 3D buildings so it shows on the ground between them. */
export const belowBuildings = (map: mapboxgl.Map) => (map.getLayer(BUILDINGS_LAYER) ? BUILDINGS_LAYER : undefined);

export function addBuildings(map: mapboxgl.Map) {
  if (map.getLayer(BUILDINGS_LAYER)) return;
  const height = ["coalesce", ["get", "height"], 6];
  map.addLayer({
    id: BUILDINGS_LAYER,
    type: "fill-extrusion",
    source: STREETS_SOURCE,
    "source-layer": "building",
    slot: "middle",
    minzoom: STREET_ZOOM - 0.5,
    filter: ["==", ["get", "extrude"], "true"],
    paint: {
      "fill-extrusion-color": ["interpolate", ["linear"], height, 0, "#161c2c", 25, "#1e2638", 80, "#2a344c"],
      "fill-extrusion-height": ["interpolate", ["linear"], ["zoom"], STREET_ZOOM - 0.5, 0, STREET_ZOOM + 0.3, height],
      "fill-extrusion-base": ["coalesce", ["get", "min_height"], 0],
      "fill-extrusion-opacity": 0.82,
      "fill-extrusion-vertical-gradient": true,
    },
  });
}

/** Space taken by the zone panel: right side on desktop, bottom sheet on mobile. */
export function panelPadding() {
  return window.innerWidth <= 760
    ? { top: 0, bottom: Math.round(window.innerHeight * 0.62), left: 0, right: 0 }
    : { top: 0, bottom: 0, left: 0, right: Math.min(424, window.innerWidth - 24) };
}

export function fitCircle(map: mapboxgl.Map, [lng, lat]: [number, number], km: number, duration = 1400) {
  map.fitBounds(km === CATALONIA_KM ? CATALONIA_BOUNDS : circleBounds(lng, lat, km), {
    padding: CIRCLE_PADDING,
    duration,
    essential: true,
  });
}

/** The selector radius closest (log scale) to the circle that fits in the view. */
export function fittingRadius(map: mapboxgl.Map): number {
  const b = map.getBounds()!;
  const lat = map.getCenter().lat;
  const wKm = (b.getEast() - b.getWest()) * 111 * Math.cos((lat * Math.PI) / 180);
  const km = Math.min(wKm, (b.getNorth() - b.getSouth()) * 111) / 2;
  return RADII.reduce((best, r) => (Math.abs(Math.log(r / km)) < Math.abs(Math.log(best / km)) ? r : best));
}

/** Zoom limits: out to all of Catalonia, in a bit beyond the 1 km circle. */
export function applyZoomLimits(map: mapboxgl.Map) {
  const c = map.getCenter();
  const zoomFor = (km: number) => map.cameraForBounds(circleBounds(c.lng, c.lat, km), { padding: CIRCLE_PADDING })?.zoom;
  const min = zoomFor(CATALONIA_KM);
  const max = zoomFor(1);
  if (min != null && Number.isFinite(min)) map.setMinZoom(Math.max(0, min - 0.15));
  if (max != null && Number.isFinite(max)) map.setMaxZoom(Math.min(22, max + 1.5));
}

/** Calls `fn` after the map stops moving (debounced), and once right away. */
export function onSettled(map: mapboxgl.Map, fn: () => void, delay = 650) {
  let timer: ReturnType<typeof setTimeout> | null = null;
  const run = () => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(fn, delay);
  };
  map.on("moveend", run);
  fn();
  return () => {
    if (timer) clearTimeout(timer);
    map.off("moveend", run);
  };
}
