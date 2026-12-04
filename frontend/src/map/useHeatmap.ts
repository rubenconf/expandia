import { useCallback, useEffect, useRef, useState } from "react";
import type mapboxgl from "mapbox-gl";

import { API_URL, type Api, type Grid } from "../api";
import { getGrid, gridKey, gridRequest, prefetchGrid, putGrid } from "../lib/cache";
import { buildFloodTint } from "../lib/flood";
import { imageCorners, renderHeatmap } from "../lib/heatmap";
import { STREETS_SOURCE, waterPolygons } from "../lib/water";
import { CATALONIA_KM, HEAT_MAX_RADIUS_KM, HEAT_RADII, belowBuildings, onSettled } from "./style";

/** Two image layers that crossfade, so a new area never blinks out before it appears. */
const LAYERS = ["heat-a", "heat-b"] as const;
const OPACITY = 0.9;
const FADE_MS = 450;
/** While Locatan downloads, the grid is requested again this often. */
const RETRY_MS = 2500;
const MAX_RETRIES = 40;
/** A partial grid replaces the one on screen only once it covers this share of the circle. */
const MIN_PARTIAL_COVERAGE = 0.6;
/** Longest wait for the flood tint before painting a new area without it. */
const TINT_WAIT_MS = 1500;

export type HeatStatus = { loading: boolean; cells: number | null; error: string | null };

const coverage = (g: Grid) => g.cells.length / Math.max(1, g.rows * g.cols * (Math.PI / 4));
const boundsKey = (g: Grid | null) => g?.bounds.map((v) => v.toFixed(4)).join(",") ?? "";

function ensureLayers(map: mapboxgl.Map, url: string, coordinates: ReturnType<typeof imageCorners>) {
  for (const id of LAYERS) {
    if (map.getSource(id)) continue;
    map.addSource(id, { type: "image", url, coordinates });
    map.addLayer(
      {
        id,
        type: "raster",
        source: id,
        slot: "middle",
        paint: {
          "raster-opacity": 0,
          "raster-opacity-transition": { duration: FADE_MS, delay: 0 },
          "raster-fade-duration": 0,
          // The night style darkens layers: this keeps the real colors.
          "raster-emissive-strength": 1,
          "raster-saturation": 0.15,
        },
      },
      belowBuildings(map),
    );
  }
}

/**
 * The viability heatmap of the circle around the map center, at radii up to 5 km. Loads
 * progressively while Locatan downloads, tints official flood zones inside it and crossfades.
 */
export function useHeatmap(
  map: mapboxgl.Map | null,
  api: Api,
  sector: string,
  brand: string,
  radiusKm: number,
  show: boolean,
  floodLayerOn: boolean,
  token: string | null,
) {
  const [grid, setGrid] = useState<Grid | null>(null);
  const [status, setStatus] = useState<HeatStatus>({ loading: false, cells: null, error: null });
  const gridRef = useRef(grid);
  gridRef.current = grid;

  const load = useCallback(
    (map: mapboxgl.Map) => {
      let request = 0;
      let timer: ReturnType<typeof setTimeout> | null = null;
      let abort: AbortController | null = null;
      const run = async (attempt = 0) => {
        if (timer) clearTimeout(timer);
        abort?.abort();
        const id = ++request;
        const { lat, lng } = map.getCenter();
        if (radiusKm > HEAT_MAX_RADIUS_KM) {
          setGrid(null);
          setStatus({ loading: false, cells: null, error: null });
          if (radiusKm !== CATALONIA_KM) HEAT_RADII.forEach((r) => prefetchGrid(api, sector, brand, [lng, lat], r));
          return;
        }
        const key = gridKey(sector, brand, radiusKm, lat, lng);
        const cached = getGrid(key);
        if (cached) {
          setGrid(cached);
          setStatus({ loading: false, cells: null, error: null });
          return;
        }
        abort = new AbortController();
        if (attempt === 0) setStatus({ loading: true, cells: null, error: null });
        try {
          const g = await api<Grid>("/api/viability/grid", {
            ...gridRequest(sector, brand, lat, lng, radiusKm),
            signal: abort.signal,
          });
          if (id !== request) return;
          if (!g.pending || !gridRef.current || coverage(g) >= MIN_PARTIAL_COVERAGE) setGrid(g);
          putGrid(key, g);
          if (g.pending && attempt < MAX_RETRIES) {
            setStatus({ loading: true, cells: g.cells.length, error: null });
            timer = setTimeout(() => void run(attempt + 1), RETRY_MS);
            return;
          }
          setStatus({ loading: false, cells: null, error: g.error });
          // Warm up the other heatmap radius from this same point.
          if (!g.pending)
            HEAT_RADII.filter((r) => r !== radiusKm).forEach((r) => prefetchGrid(api, sector, brand, [lng, lat], r));
        } catch (e) {
          if (id === request && !abort?.signal.aborted)
            setStatus({ loading: false, cells: null, error: (e as Error).message });
        }
      };
      const stop = onSettled(map, () => void run());
      return () => {
        request++;
        if (timer) clearTimeout(timer);
        abort?.abort();
        stop();
      };
    },
    [api, sector, brand, radiusKm],
  );

  useEffect(() => (map ? load(map) : undefined), [map, load]);

  useEffect(() => setGrid(null), [sector, brand]);

  // Flood tint for the grid's bounds (not drawn while the flood layer itself is on).
  const [tint, setTint] = useState<{ key: string; canvas: HTMLCanvasElement | null } | null>(null);
  const key = boundsKey(grid);
  useEffect(() => {
    if (!grid || !show || floodLayerOn || !token || tint?.key === key) return;
    let done = false;
    const giveUp = setTimeout(() => !done && setTint({ key, canvas: null }), TINT_WAIT_MS);
    buildFloodTint(API_URL, token, grid.bounds)
      .then((canvas) => setTint({ key, canvas }))
      .catch(() => setTint({ key, canvas: null }))
      .finally(() => {
        done = true;
        clearTimeout(giveUp);
      });
    return () => clearTimeout(giveUp);
    // The tint depends on the bounds only: progressive updates of the same area reuse it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, show, floodLayerOn, token]);

  // Water tiles arriving change the coastline cut-out: repaint.
  const [waterVersion, setWaterVersion] = useState(0);
  useEffect(() => {
    if (!map) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const onData = (e: mapboxgl.MapSourceDataEvent) => {
      if (e.sourceId !== STREETS_SOURCE || !e.isSourceLoaded) return;
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => setWaterVersion((v) => v + 1), 300);
    };
    map.on("sourcedata", onData);
    return () => {
      if (timer) clearTimeout(timer);
      map.off("sourcedata", onData);
    };
  }, [map]);

  // Paint into the hidden layer, then crossfade it in once the image is decoded.
  const activeRef = useRef(0);
  const seqRef = useRef(0);
  useEffect(() => {
    if (!map) return;
    const seq = ++seqRef.current;
    if (!grid?.cells.length || !show) {
      for (const id of LAYERS) if (map.getLayer(id)) map.setPaintProperty(id, "raster-opacity", 0);
      return;
    }
    const waitingTint = !floodLayerOn && token && tint?.key !== key;
    if (waitingTint) return;
    const url = renderHeatmap(grid, waterPolygons(map, grid.bounds), floodLayerOn ? null : (tint?.canvas ?? null));
    const coordinates = imageCorners(grid.bounds);
    ensureLayers(map, url, coordinates);
    const next = 1 - activeRef.current;
    const img = new Image();
    img.onload = () => {
      if (seq !== seqRef.current) return;
      (map.getSource(LAYERS[next]) as mapboxgl.ImageSource).updateImage({ url, coordinates });
      setTimeout(() => {
        if (seq !== seqRef.current) return;
        map.setPaintProperty(LAYERS[next], "raster-opacity", OPACITY);
        map.setPaintProperty(LAYERS[activeRef.current], "raster-opacity", 0);
        activeRef.current = next;
      }, 80);
    };
    img.src = url;
  }, [map, grid, show, floodLayerOn, token, tint, key, waterVersion]);

  return { grid, status };
}
