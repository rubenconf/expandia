import { useEffect, useRef, useState } from "react";
import mapboxgl from "mapbox-gl";

import type { Api, Place } from "../api";
import { distanceKm, fmtDistance } from "../lib/geo";
import { matchBuildings } from "./buildings";
import { COMPETITOR_COLOR, OWN_COLOR, STREET_ZOOM, onSettled } from "./style";

const SOURCE = "places";
const BIZ_SOURCE = "biz-buildings";
const BIZ_LAYER = "biz-buildings-3d";
export const PLACE_LAYERS = ["places-points", BIZ_LAYER];
const CLUSTER_LAYERS = ["places-clusters", "places-cluster-count"];
/** Places are requested with this margin around the view, so small pans need no new request. */
const MARGIN = 0.25;
/** Largest bbox side the backend accepts (degrees). */
const MAX_SPAN_DEG = 4;

type Bbox = { west: number; south: number; east: number; north: number };
export type PlacesInfo = { own: number; competitors: number; error: string | null };

const kindColor = (own: string, competitor: string): mapboxgl.ExpressionSpecification => [
  "match",
  ["get", "kind"],
  "own",
  own,
  competitor,
];

function addLayers(map: mapboxgl.Map) {
  map.addSource(SOURCE, {
    type: "geojson",
    data: { type: "FeatureCollection", features: [] },
    cluster: true,
    clusterRadius: 42,
    clusterMaxZoom: STREET_ZOOM - 1,
    clusterProperties: { own: ["+", ["get", "own"]] },
  });
  const hasOwn: mapboxgl.ExpressionSpecification = [">", ["get", "own"], 0];
  map.addLayer({
    id: "places-clusters",
    type: "circle",
    source: SOURCE,
    slot: "top",
    filter: ["has", "point_count"],
    paint: {
      "circle-color": ["case", hasOwn, "rgba(16,185,129,0.25)", "rgba(148,163,184,0.22)"],
      "circle-stroke-color": ["case", hasOwn, OWN_COLOR, "rgba(203,213,225,0.6)"],
      "circle-stroke-width": 1,
      "circle-radius": ["interpolate", ["linear"], ["get", "point_count"], 2, 11, 25, 17, 100, 23],
      "circle-emissive-strength": 1,
    },
  });
  map.addLayer({
    id: "places-cluster-count",
    type: "symbol",
    source: SOURCE,
    slot: "top",
    filter: ["has", "point_count"],
    layout: {
      "text-field": ["get", "point_count_abbreviated"],
      "text-size": 11,
      "text-font": ["DIN Pro Medium", "Arial Unicode MS Regular"],
      "text-allow-overlap": true,
      "text-ignore-placement": true,
    },
    paint: { "text-color": "#f1f5f9", "text-emissive-strength": 1 },
  });
  map.addLayer({
    id: "places-points",
    type: "circle",
    source: SOURCE,
    slot: "top",
    filter: ["!", ["has", "point_count"]],
    paint: {
      "circle-color": kindColor(OWN_COLOR, COMPETITOR_COLOR),
      "circle-radius": [
        "interpolate",
        ["linear"],
        ["zoom"],
        12,
        ["match", ["get", "kind"], "own", 5, 3.5],
        17,
        ["match", ["get", "kind"], "own", 8, 6],
      ],
      "circle-stroke-color": "#0b1020",
      "circle-stroke-width": 1.5,
      "circle-pitch-alignment": "map",
      "circle-emissive-strength": 1,
    },
  });
  map.addLayer({
    id: "places-labels",
    type: "symbol",
    source: SOURCE,
    slot: "top",
    minzoom: STREET_ZOOM,
    filter: ["all", ["!", ["has", "point_count"]], ["!=", ["get", "name"], ""]],
    layout: {
      "text-field": ["get", "name"],
      "text-size": 11,
      "text-font": ["DIN Pro Medium", "Arial Unicode MS Regular"],
      "text-anchor": "bottom",
      "text-offset": [0, -0.9],
      "text-max-width": 9,
      "text-optional": true,
      "symbol-sort-key": ["match", ["get", "kind"], "own", 0, 1],
    },
    paint: {
      "text-color": kindColor("#a7f3d0", "#fed7aa"),
      "text-halo-color": "rgba(8, 11, 20, 0.92)",
      "text-halo-width": 1.4,
      "text-emissive-strength": 1,
    },
  });
  map.addSource(BIZ_SOURCE, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
  map.addLayer({
    id: BIZ_LAYER,
    type: "fill-extrusion",
    source: BIZ_SOURCE,
    slot: "middle",
    minzoom: STREET_ZOOM - 0.5,
    paint: {
      "fill-extrusion-color": kindColor(OWN_COLOR, COMPETITOR_COLOR),
      // Slightly taller than the base building so the two never z-fight.
      "fill-extrusion-height": [
        "interpolate",
        ["linear"],
        ["zoom"],
        STREET_ZOOM - 0.5,
        0,
        STREET_ZOOM + 0.3,
        ["+", ["get", "height"], 0.4],
      ],
      "fill-extrusion-base": ["get", "min_height"],
      "fill-extrusion-opacity": 0.95,
      "fill-extrusion-emissive-strength": 0.65,
    },
  });
}

function toFeatures(places: Place[]): GeoJSON.FeatureCollection<GeoJSON.Point> {
  return {
    type: "FeatureCollection",
    features: places.map((p) => ({
      type: "Feature",
      geometry: { type: "Point", coordinates: [p.lng, p.lat] },
      properties: {
        kind: p.kind,
        own: p.kind === "own" ? 1 : 0,
        name: p.name ?? p.brand ?? "",
        brand: p.brand ?? "",
        category: p.category ?? "",
        osm_id: p.osm_id,
        lat: p.lat,
        lng: p.lng,
      },
    })),
  };
}

/** Popup content built with textContent: OSM names are never parsed as HTML. */
function popupContent(props: Record<string, unknown>, from: { lat: number; lng: number }, fromPoint: boolean) {
  const own = props.kind === "own";
  const root = document.createElement("div");
  const name = document.createElement("div");
  name.className = "biz-name";
  name.textContent = String(props.name || props.brand || (own ? "Own location" : "Competitor"));
  const badge = document.createElement("span");
  badge.className = `biz-badge ${own ? "own" : "competitor"}`;
  badge.textContent = own ? "Your brand" : "Competitor";
  const meta = document.createElement("div");
  meta.className = "biz-meta";
  const d = distanceKm(from.lat, from.lng, Number(props.lat), Number(props.lng));
  meta.textContent = [
    props.category || null,
    props.brand && props.brand !== props.name ? `Brand: ${props.brand}` : null,
    `${fmtDistance(d)} from the ${fromPoint ? "selected point" : "map center"}`,
  ]
    .filter(Boolean)
    .join(" · ");
  root.append(name, badge, meta);
  return root;
}

function viewBbox(map: mapboxgl.Map): Bbox {
  const b = map.getBounds()!;
  return { west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() };
}

/**
 * Own locations and competitors: clustered at low zoom (only with the toggle on), always visible at
 * street level with names, and the buildings that contain them painted in their color.
 */
export function usePlaces(
  map: mapboxgl.Map | null,
  api: Api,
  sector: string,
  brand: string,
  toggled: boolean,
  point: { lat: number; lng: number } | null,
): PlacesInfo | null {
  const [info, setInfo] = useState<PlacesInfo | null>(null);
  const [streetZoom, setStreetZoom] = useState(false);
  const visible = toggled || streetZoom;
  const placesRef = useRef(toFeatures([]));
  const loadedRef = useRef<{ key: string; b: Bbox } | null>(null);
  const highlightRef = useRef<() => void>(() => undefined);
  const pointRef = useRef(point);
  pointRef.current = point;

  useEffect(() => {
    if (!map) return;
    if (!map.getSource(SOURCE)) addLayers(map);
    const onZoom = () => setStreetZoom(map.getZoom() >= STREET_ZOOM);
    onZoom();
    map.on("zoomend", onZoom);

    // Buildings: recomputed when the map moves or street tiles load.
    let timer: ReturnType<typeof setTimeout> | null = null;
    const highlight = () => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        const src = map.getSource(BIZ_SOURCE) as mapboxgl.GeoJSONSource;
        const street = map.getZoom() >= STREET_ZOOM - 0.5;
        const { buildings, matched } = street
          ? matchBuildings(map, placesRef.current)
          : { buildings: toFeatures([]), matched: [] };
        src.setData(buildings);
        // A business painted on its building no longer needs its dot.
        map.setFilter("places-points", ["all", ["!", ["has", "point_count"]], ["!", ["in", ["get", "osm_id"], ["literal", matched]]]]);
      }, 250);
    };
    highlightRef.current = highlight;
    const onSource = (e: mapboxgl.MapSourceDataEvent) => {
      if (e.sourceId === "streets" && e.isSourceLoaded) highlight();
    };
    map.on("moveend", highlight);
    map.on("sourcedata", onSource);

    // Popups: on hover (temporary) and on click (pinned).
    const hover = new mapboxgl.Popup({ closeButton: false, closeOnClick: false, offset: 12, className: "biz-popup", maxWidth: "260px" });
    let pinned: mapboxgl.Popup | null = null;
    const show = (popup: mapboxgl.Popup, f: mapboxgl.GeoJSONFeature) => {
      const p = f.properties ?? {};
      const from = pointRef.current ?? map.getCenter();
      popup.setLngLat([p.lng, p.lat]).setDOMContent(popupContent(p, from, !!pointRef.current)).addTo(map);
    };
    type Ev = mapboxgl.MapMouseEvent & { features?: mapboxgl.GeoJSONFeature[] };
    const onEnter = (ev: Ev) => {
      map.getCanvas().style.cursor = "pointer";
      if (ev.features?.[0] && !pinned) show(hover, ev.features[0]);
    };
    const onLeave = () => {
      map.getCanvas().style.cursor = "";
      hover.remove();
    };
    const onClick = (ev: Ev) => {
      if (!ev.features?.[0]) return;
      hover.remove();
      pinned?.remove();
      const p = new mapboxgl.Popup({ offset: 12, className: "biz-popup", maxWidth: "260px" });
      p.on("close", () => pinned === p && (pinned = null));
      pinned = p;
      show(p, ev.features[0]);
    };
    for (const layer of PLACE_LAYERS) {
      map.on("mouseenter", layer, onEnter);
      map.on("mouseleave", layer, onLeave);
      map.on("click", layer, onClick);
    }
    return () => {
      if (timer) clearTimeout(timer);
      map.off("zoomend", onZoom);
      map.off("moveend", highlight);
      map.off("sourcedata", onSource);
      for (const layer of PLACE_LAYERS) {
        map.off("mouseenter", layer, onEnter);
        map.off("mouseleave", layer, onLeave);
        map.off("click", layer, onClick);
      }
      hover.remove();
      pinned?.remove();
    };
  }, [map]);

  useEffect(() => {
    if (!map) return;
    for (const id of CLUSTER_LAYERS) map.setLayoutProperty(id, "visibility", toggled ? "visible" : "none");
    for (const id of ["places-points", "places-labels", BIZ_LAYER])
      map.setLayoutProperty(id, "visibility", visible ? "visible" : "none");
    if (!visible) return;

    let request = 0;
    const load = async () => {
      const v = viewBbox(map);
      const key = `${sector}|${brand}`;
      const last = loadedRef.current;
      if (last?.key === key && v.west >= last.b.west && v.east <= last.b.east && v.south >= last.b.south && v.north <= last.b.north)
        return;
      const [cx, cy] = [(v.west + v.east) / 2, (v.south + v.north) / 2];
      const half = (span: number) => Math.min(span * (0.5 + MARGIN), MAX_SPAN_DEG / 2);
      const [hx, hy] = [half(v.east - v.west), half(v.north - v.south)];
      const b = { west: cx - hx, south: cy - hy, east: cx + hx, north: cy + hy };
      const qs = new URLSearchParams({ sector, bbox: [b.west, b.south, b.east, b.north].map((x) => x.toFixed(5)).join(",") });
      if (brand) qs.set("brand", brand);
      const id = ++request;
      try {
        const places = await api<Place[]>(`/api/places?${qs}`);
        if (id !== request) return;
        placesRef.current = toFeatures(places);
        (map.getSource(SOURCE) as mapboxgl.GeoJSONSource).setData(placesRef.current);
        loadedRef.current = { key, b };
        highlightRef.current();
        const own = places.filter((p) => p.kind === "own").length;
        setInfo({ own, competitors: places.length - own, error: null });
      } catch (e) {
        if (id === request) setInfo({ own: 0, competitors: 0, error: (e as Error).message });
      }
    };
    const stop = onSettled(map, () => void load());
    return () => {
      request++;
      stop();
    };
  }, [map, api, sector, brand, toggled, visible]);

  return toggled ? info : null;
}
