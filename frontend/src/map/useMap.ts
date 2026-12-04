import { useEffect, useRef, useState } from "react";
import mapboxgl from "mapbox-gl";
import "mapbox-gl/dist/mapbox-gl.css";

import { API_URL } from "../api";
import { addWaterProbe } from "../lib/water";
import { CATALONIA_BOUNDS, CIRCLE_PADDING, addBuildings, applyZoomLimits } from "./style";

export const MAPBOX_TOKEN = (import.meta.env.VITE_MAPBOX_TOKEN ?? "").trim();

/** The Mapbox map, created once; `null` until its style is loaded. */
export function useMap(container: React.RefObject<HTMLDivElement | null>, token: string | null) {
  const [map, setMap] = useState<mapboxgl.Map | null>(null);
  const tokenRef = useRef(token);
  tokenRef.current = token;
  useEffect(() => {
    if (!MAPBOX_TOKEN || !container.current) return;
    mapboxgl.accessToken = MAPBOX_TOKEN;
    const m = new mapboxgl.Map({
      container: container.current,
      style: "mapbox://styles/mapbox/standard",
      bounds: CATALONIA_BOUNDS,
      fitBoundsOptions: { padding: CIRCLE_PADDING },
      pitch: 45,
      bearing: -12,
      config: {
        basemap: { lightPreset: "night", showPointOfInterestLabels: false, showTransitLabels: false, show3dObjects: false },
      },
      // Flood tiles go through the authenticated backend proxy.
      transformRequest: (url) =>
        url.startsWith(`${API_URL}/api/`) && tokenRef.current
          ? { url, headers: { Authorization: `Bearer ${tokenRef.current}` } }
          : { url },
    });
    // Zoom around the center, so the analyzed point stays put; a click analyzes, so no double-click zoom.
    m.scrollZoom.enable({ around: "center" });
    m.touchZoomRotate.enable({ around: "center" });
    m.doubleClickZoom.disable();
    m.addControl(new mapboxgl.NavigationControl({ visualizePitch: true }), "bottom-right");
    m.addControl(new mapboxgl.ScaleControl({ maxWidth: 110, unit: "metric" }), "bottom-left");
    m.on("style.load", () => {
      addWaterProbe(m);
      addBuildings(m);
      m.setFog({
        color: "rgb(8, 11, 20)",
        "high-color": "rgb(14, 20, 38)",
        "horizon-blend": 0.06,
        "space-color": "rgb(5, 7, 14)",
        "star-intensity": 0.2,
      });
      applyZoomLimits(m);
      setMap(m);
    });
    m.on("resize", () => applyZoomLimits(m));
    return () => {
      setMap(null);
      m.remove();
    };
  }, [container]);
  return map;
}
