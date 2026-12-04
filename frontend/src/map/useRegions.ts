import { useEffect, useState } from "react";
import mapboxgl from "mapbox-gl";

import type { Api } from "../api";
import { belowBuildings } from "./style";

const SOURCE = "comarques";
const FILL = "comarques-fill";
const LINE = "comarques-line";

/** Fill color by competitor rank (0 = fewest, 1 = most). */
const STOPS: [number, string][] = [
  [0, "#16a34a"],
  [0.25, "#84cc16"],
  [0.5, "#facc15"],
  [0.75, "#f97316"],
  [1, "#dc2626"],
];
export const REGION_GRADIENT = `linear-gradient(90deg, ${STOPS.map(([t, c]) => `${c} ${t * 100}%`).join(", ")})`;

type RegionCount = { id: string; name: string; competitors: number };
export type RegionRange = { min: number; max: number };

function addLayers(map: mapboxgl.Map, geo: GeoJSON.FeatureCollection) {
  map.addSource(SOURCE, { type: "geojson", data: geo });
  const hovered: mapboxgl.ExpressionSpecification = ["boolean", ["feature-state", "hover"], false];
  map.addLayer(
    {
      id: FILL,
      type: "fill",
      source: SOURCE,
      slot: "middle",
      layout: { visibility: "none" },
      paint: {
        "fill-color": [
          "case",
          ["==", ["coalesce", ["feature-state", "t"], -1], -1],
          "rgba(0,0,0,0)",
          ["interpolate", ["linear"], ["feature-state", "t"], ...STOPS.flat()],
        ],
        "fill-opacity": ["case", hovered, 0.88, 0.72],
        "fill-emissive-strength": 1,
      },
    },
    belowBuildings(map),
  );
  map.addLayer(
    {
      id: LINE,
      type: "line",
      source: SOURCE,
      slot: "middle",
      layout: { visibility: "none" },
      paint: {
        "line-color": ["case", hovered, "#ffffff", "rgba(15, 23, 42, 0.85)"],
        "line-width": ["case", hovered, 2.5, 1.2],
        "line-emissive-strength": 1,
      },
    },
    belowBuildings(map),
  );
}

/** Percentile rank, so colors spread evenly over the comarques whatever the counts. */
function ranks(counts: number[]): (c: number) => number {
  const sorted = [...counts].sort((a, b) => a - b);
  return (c) =>
    sorted.length > 1 ? (sorted.indexOf(c) + sorted.lastIndexOf(c)) / 2 / (sorted.length - 1) : 0.5;
}

/** Comarques colored by number of competitors of the sector, shown in the wide radii. */
export function useRegions(map: mapboxgl.Map | null, api: Api, sector: string, brand: string, visible: boolean) {
  const [ready, setReady] = useState(false);
  const [range, setRange] = useState<RegionRange | null>(null);

  useEffect(() => {
    if (!map) return;
    let cancelled = false;
    api<GeoJSON.FeatureCollection>("/api/regions/geometry")
      .then((geo) => {
        if (cancelled) return;
        if (!map.getSource(SOURCE)) addLayers(map, geo);
        setReady(true);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [map, api]);

  useEffect(() => {
    if (!map || !ready) return;
    let cancelled = false;
    const qs = new URLSearchParams({ sector });
    if (brand) qs.set("brand", brand);
    setRange(null);
    map.removeFeatureState({ source: SOURCE });
    api<{ regions: RegionCount[] }>(`/api/regions?${qs}`)
      .then(({ regions }) => {
        if (cancelled || !regions.length) return;
        const counts = regions.map((r) => r.competitors);
        const rank = ranks(counts);
        for (const r of regions)
          map.setFeatureState({ source: SOURCE, id: Number(r.id) }, { t: rank(r.competitors), competitors: r.competitors });
        setRange({ min: Math.min(...counts), max: Math.max(...counts) });
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [map, ready, api, sector, brand]);

  useEffect(() => {
    if (!map || !ready) return;
    for (const id of [FILL, LINE]) map.setLayoutProperty(id, "visibility", visible ? "visible" : "none");
  }, [map, ready, visible]);

  // Hover: name and competitor count.
  useEffect(() => {
    if (!map || !ready) return;
    const popup = new mapboxgl.Popup({ closeButton: false, closeOnClick: false, offset: 10, className: "biz-popup", maxWidth: "240px" });
    let hovered: string | number | null = null;
    const clear = () => {
      if (hovered != null) map.setFeatureState({ source: SOURCE, id: hovered }, { hover: false });
      hovered = null;
      popup.remove();
    };
    const onMove = (ev: mapboxgl.MapMouseEvent & { features?: mapboxgl.GeoJSONFeature[] }) => {
      const f = ev.features?.[0];
      if (f?.id == null) return clear();
      if (hovered !== f.id) {
        clear();
        hovered = f.id;
        map.setFeatureState({ source: SOURCE, id: f.id }, { hover: true });
      }
      const competitors = map.getFeatureState({ source: SOURCE, id: f.id })?.competitors;
      const el = document.createElement("div");
      const name = document.createElement("strong");
      name.textContent = String(f.properties?.name ?? "");
      const count = document.createElement("div");
      count.textContent = typeof competitors === "number" ? `${competitors} competitors` : "No data";
      el.append(name, count);
      popup.setLngLat(ev.lngLat).setDOMContent(el).addTo(map);
    };
    map.on("mousemove", FILL, onMove);
    map.on("mouseleave", FILL, clear);
    return () => {
      map.off("mousemove", FILL, onMove);
      map.off("mouseleave", FILL, clear);
      clear();
    };
  }, [map, ready]);

  return range;
}
