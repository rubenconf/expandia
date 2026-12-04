/** In-memory cache of complete API answers (heatmap grids and point analyses), for one hour. */
import { post, type Api, type Grid, type PointAnalysis } from "../api";

const TTL_MS = 60 * 60 * 1000;
const MAX_ENTRIES = 200;
const entries = new Map<string, { t: number; v: unknown }>();
const inflight = new Set<string>();

function get<T>(key: string): T | null {
  const e = entries.get(key);
  return e && Date.now() - e.t < TTL_MS ? (e.v as T) : null;
}

function put(key: string, v: unknown) {
  if (entries.size >= MAX_ENTRIES) entries.delete(entries.keys().next().value as string);
  entries.set(key, { t: Date.now(), v });
}

const brandKey = (brand: string) => brand.trim().toLowerCase();

/** The center is rounded so that small pans reuse the entry. */
export function gridKey(sector: string, brand: string, radiusKm: number, lat: number, lng: number) {
  const q = radiusKm >= 5 ? 200 : 1000;
  return `grid|${sector}|${brandKey(brand)}|${radiusKm}|${Math.round(lat * q)},${Math.round(lng * q)}`;
}

export const getGrid = (key: string) => get<Grid>(key);

export function putGrid(key: string, g: Grid) {
  if (!g.pending && !g.error) put(key, g);
}

export const pointKey = (sector: string, brand: string, lat: number, lng: number) =>
  `point|${sector}|${brandKey(brand)}|${lat.toFixed(4)},${lng.toFixed(4)}`;

export const getPoint = (key: string) => get<PointAnalysis>(key);

export function putPoint(key: string, p: PointAnalysis) {
  if (!p.error) put(key, p);
}

export function gridRequest(sector: string, brand: string, lat: number, lng: number, radiusKm: number, prefetch = false) {
  return post({ center: { lat, lng }, radius_km: radiusKm, sector, brand: brand || null, prefetch });
}

/** Warms the backend and this cache for a circle the user is likely to open next. */
export function prefetchGrid(api: Api, sector: string, brand: string, [lng, lat]: [number, number], radiusKm: number) {
  const key = gridKey(sector, brand, radiusKm, lat, lng);
  if (getGrid(key) || inflight.has(key)) return;
  inflight.add(key);
  api<Grid>("/api/viability/grid", gridRequest(sector, brand, lat, lng, radiusKm, true))
    .then((g) => putGrid(key, g))
    .catch(() => undefined)
    .finally(() => inflight.delete(key));
}
