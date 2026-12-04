import { useEffect, useRef, useState } from "react";

import { useApi, type Candidate, type Grid, type Sector } from "../api";
import { useAccessToken } from "../hooks/useAccessToken";
import { useAdvisor } from "../hooks/useAdvisor";
import { useServiceStatus } from "../hooks/useServiceStatus";
import { cityById, type Profile } from "../lib/profile";
import { useFloodLayer, useSearchPins } from "../map/overlays";
import { CATALONIA_KM, HEAT_MAX_RADIUS_KM, fitCircle, fittingRadius, panelPadding } from "../map/style";
import { MAPBOX_TOKEN, useMap } from "../map/useMap";
import { useHeatmap } from "../map/useHeatmap";
import { usePlaces } from "../map/usePlaces";
import { usePointPicker, type Point } from "../map/usePointPicker";
import { useRegions } from "../map/useRegions";
import AdvisorCard from "./AdvisorCard";
import ChatBar from "./ChatBar";
import Legend from "./Legend";
import RadiusRail from "./RadiusRail";
import ServiceAlert from "./ServiceAlert";
import TopBar from "./TopBar";
import ZonePanel from "./ZonePanel";

const NO_PADDING = { top: 0, bottom: 0, left: 0, right: 0 };

/** Heatmap score of the cell that contains a point (what its color shows). */
function areaScoreAt(grid: Grid | null, p: Point): number | null {
  let best: { d: number; score: number } | null = null;
  for (const c of grid?.cells ?? []) {
    const d = Math.max(Math.abs(c.lat - p.lat), Math.abs(c.lng - p.lng));
    if (!best || d < best.d) best = { d, score: c.score };
  }
  return grid && best && best.d <= grid.step * 0.75 ? best.score : null;
}

type Props = { profile: Profile; sector: Sector; onEditProfile: () => void };

export default function ExpansionMap({ profile, sector, onEditProfile }: Props) {
  const api = useApi();
  const token = useAccessToken();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const map = useMap(containerRef, token);

  const [radiusKm, setRadiusKm] = useState(CATALONIA_KM);
  const [showHeat, setShowHeat] = useState(true);
  const [showPlaces, setShowPlaces] = useState(true);
  const [floodOn, setFloodOn] = useState(false);
  const [floodLevel, setFloodLevel] = useState(2);
  const { point, setPoint, waterNotice } = usePointPicker(map);

  const { grid, status } = useHeatmap(map, api, profile.sector, profile.brand, radiusKm, showHeat, floodOn, token);
  const places = usePlaces(map, api, profile.sector, profile.brand, showPlaces, point);
  const regions = useRegions(map, api, profile.sector, profile.brand, radiusKm > HEAT_MAX_RADIUS_KM);
  const advisor = useAdvisor(api, profile.sector, profile.brand);
  // Checked again after every advisor answer, which may have hit a failing service.
  const failingServices = useServiceStatus(api, advisor.view);
  useFloodLayer(map, floodOn, floodLevel, !!token);
  useSearchPins(map, advisor.view?.kind === "answer" ? advisor.view.answer.candidates : []);

  // A gesture that zooms picks the selector radius that best fits the view.
  useEffect(() => {
    if (!map) return;
    const onMoveEnd = (ev: { originalEvent?: unknown }) => ev.originalEvent && setRadiusKm(fittingRadius(map));
    map.on("moveend", onMoveEnd);
    return () => void map.off("moveend", onMoveEnd);
  }, [map]);

  // The starting area changed in the profile.
  const fittedCity = useRef(profile.city);
  useEffect(() => {
    if (!map || fittedCity.current === profile.city) return;
    fittedCity.current = profile.city;
    fitCircle(map, cityById(profile.city).center, radiusKm, 1600);
  }, [map, profile.city, radiusKm]);

  useEffect(() => setPoint(null), [profile.sector, profile.brand]);

  const ask = async (message: string) => {
    const answer = await advisor.ask(message, point);
    const best = answer?.candidates[0];
    if (!map || !answer?.search || !best) return;
    // "Where should I open…?": frame the searched town with the pins, open option 1 if it is the
    // profile's sector (the zone panel analyzes that sector).
    setRadiusKm(5);
    fitCircle(map, [answer.search.lng, answer.search.lat], 5);
    if (answer.search.sectorId === profile.sector) setPoint({ lat: best.lat, lng: best.lng });
  };

  const pickCandidate = (c: Candidate) => {
    if (!map) return;
    const sameSector = advisor.view?.kind === "answer" && advisor.view.answer.search?.sectorId === profile.sector;
    if (sameSector) setPoint({ lat: c.lat, lng: c.lng });
    map.flyTo({
      center: [c.lng, c.lat],
      zoom: Math.max(map.getZoom(), 14.5),
      padding: sameSector ? panelPadding() : undefined,
      duration: 1200,
      essential: true,
    });
  };

  const pickRadius = (km: number) => {
    // Leaving the whole-Catalonia view zooms into the selected point or the profile's city.
    const c = map?.getCenter();
    const from: [number, number] =
      radiusKm === CATALONIA_KM ? (point ? [point.lng, point.lat] : cityById(profile.city).center) : [c?.lng ?? 0, c?.lat ?? 0];
    setRadiusKm(km);
    if (map) fitCircle(map, from, km);
  };

  if (!MAPBOX_TOKEN) {
    return (
      <main className="fullscreen-center">
        <p className="auth-error">Set VITE_MAPBOX_TOKEN in frontend/.env.local to load the map.</p>
      </main>
    );
  }

  return (
    <div className="fullscreen-stage">
      <div ref={containerRef} className="map-canvas" />

      <TopBar
        profile={profile}
        sectorLabel={sector.label}
        status={status}
        waterNotice={waterNotice}
        toggles={[
          ["Viability", showHeat, setShowHeat],
          ["Locations", showPlaces, setShowPlaces],
          ["Flood risk", floodOn, setFloodOn],
        ]}
        onEditProfile={onEditProfile}
      />

      <div className="left-stack">
        <RadiusRail radiusKm={radiusKm} onPick={pickRadius} />
        {advisor.view && (
          <AdvisorCard
            view={advisor.view}
            profileSector={profile.sector}
            onClose={() => advisor.setView(null)}
            onPickCandidate={pickCandidate}
          />
        )}
        <ServiceAlert failing={failingServices} />
        <Legend radiusKm={radiusKm} regions={regions} places={places} grid={grid} tinted={showHeat && !floodOn} hint={!point} />
      </div>

      <ChatBar
        loading={advisor.view?.kind === "loading"}
        hasPoint={!!point}
        shifted={!!point}
        history={advisor.history}
        onSubmit={(m) => void ask(m)}
        onDelete={advisor.remove}
        onPickHistory={(turn) => {
          advisor.setView({ kind: "saved", turn });
          if (map && turn.lat != null && turn.lng != null) {
            setPoint({ lat: turn.lat, lng: turn.lng });
            map.flyTo({ center: [turn.lng, turn.lat], padding: panelPadding(), duration: 1200, essential: true });
          }
        }}
      />

      {point && (
        <ZonePanel
          profile={profile}
          sectorLabel={sector.label}
          point={point}
          areaScore={areaScoreAt(grid, point)}
          floodLevel={floodLevel}
          onFloodLevel={(v) => {
            setFloodOn(true);
            setFloodLevel(v);
          }}
          onClose={() => {
            setPoint(null);
            map?.easeTo({ padding: NO_PADDING, duration: 400 });
          }}
        />
      )}
    </div>
  );
}
