import { useEffect, useState } from "react";
import mapboxgl from "mapbox-gl";

import { isWater, waterPolygons } from "../lib/water";
import { panelPadding } from "./style";
import { PLACE_LAYERS } from "./usePlaces";

export type Point = { lat: number; lng: number };

/**
 * The point picked on the map, with its marker. A click zooms into a cluster or analyzes the
 * point; clicks on a business or on water are ignored (water shows a short notice).
 */
export function usePointPicker(map: mapboxgl.Map | null) {
  const [point, setPoint] = useState<Point | null>(null);
  const [waterNotice, setWaterNotice] = useState(false);

  useEffect(() => {
    if (!map) return;
    const onClick = (ev: mapboxgl.MapMouseEvent) => {
      const at = (layers: string[]) =>
        map.queryRenderedFeatures(ev.point, { layers: layers.filter((l) => map.getLayer(l)) });
      if (at(PLACE_LAYERS).length) return;
      const cluster = at(["places-clusters"])[0];
      if (cluster) {
        const [lng, lat] = (cluster.geometry as GeoJSON.Point).coordinates;
        map.easeTo({ center: [lng, lat], zoom: map.getZoom() + 2 });
        return;
      }
      const { lng, lat } = ev.lngLat;
      const r = 0.001;
      if (isWater(lng, lat, waterPolygons(map, [lng - r, lat - r, lng + r, lat + r]))) {
        setWaterNotice(true);
        setTimeout(() => setWaterNotice(false), 2800);
        return;
      }
      setPoint({ lat: Number(lat.toFixed(6)), lng: Number(lng.toFixed(6)) });
      map.easeTo({ center: ev.lngLat, padding: panelPadding(), duration: 800, essential: true });
    };
    map.on("click", onClick);
    return () => void map.off("click", onClick);
  }, [map]);

  useEffect(() => {
    if (!map || !point) return;
    const el = document.createElement("div");
    el.className = "pick-marker";
    const marker = new mapboxgl.Marker({ element: el }).setLngLat([point.lng, point.lat]).addTo(map);
    return () => void marker.remove();
  }, [map, point]);

  return { point, setPoint, waterNotice };
}
