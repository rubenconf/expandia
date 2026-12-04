import { useEffect, useState } from "react";

import { VERDICT_LABEL, post, useApi, type Factor, type PointAnalysis } from "../api";
import { getPoint, pointKey, putPoint } from "../lib/cache";
import { FLOOD_SCENARIOS } from "../lib/flood";
import { displayScore, scoreCss } from "../lib/heatmap";
import type { Profile } from "../lib/profile";

type Props = {
  profile: Profile;
  sectorLabel: string;
  point: { lat: number; lng: number };
  /** Score of the heatmap cell around the point (what the map color shows). */
  areaScore: number | null;
  floodLevel: number;
  onFloodLevel: (level: number) => void;
  onClose: () => void;
};

const ENVIRONMENT: Record<PointAnalysis["location"]["environment"], string> = {
  urban: "Urban area",
  suburban: "Suburban area",
  rural: "Rural area",
  isolated: "Isolated area",
  mountain: "Mountain area",
};

const ICON: Record<Factor["key"], string> = {
  income: "€",
  population: "◍",
  price: "m²",
  flood: "≈",
  competition: "⌖",
};

/** Point vs area difference from which the panel explains why they differ. */
const AREA_GAP = 8;
const NEARBY_SHOWN = 6;
const nf = new Intl.NumberFormat("en-GB", { maximumFractionDigits: 1 });

function pointReason(d: PointAnalysis): string | null {
  if (d.flood === "t10" || d.flood === "t100" || d.flood === "t500")
    return `it is inside the official ${d.flood.toUpperCase()} flood zone`;
  const note = d.factors.find((f) => f.key === "competition")?.note ?? "";
  if (note.startsWith("Own location")) return "your own location is very close";
  if (note.startsWith("Saturated")) return "competition is saturated right here";
  if (note.startsWith("Under-served")) return "it is an under-served spot";
  return null;
}

function ScoreRing({ score }: { score: number }) {
  const r = 34;
  const c = 2 * Math.PI * r;
  const color = scoreCss(displayScore(score));
  return (
    <svg className="score-ring" viewBox="0 0 84 84" aria-hidden="true">
      <circle cx="42" cy="42" r={r} className="ring-bg" />
      <circle cx="42" cy="42" r={r} className="ring-fg" stroke={color} strokeDasharray={`${(score / 100) * c} ${c}`} transform="rotate(-90 42 42)" />
      <text x="42" y="47" textAnchor="middle" fill={color}>
        {score}
      </text>
    </svg>
  );
}

function Kpi({ label, children, className }: { label: string; children: React.ReactNode; className?: string }) {
  return (
    <div className="kpi">
      <span>{label}</span>
      <strong className={className}>{children}</strong>
    </div>
  );
}

function usePointAnalysis(profile: Profile, point: { lat: number; lng: number }) {
  const api = useApi();
  const [data, setData] = useState<PointAnalysis | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const key = pointKey(profile.sector, profile.brand, point.lat, point.lng);
    setError(null);
    setData(getPoint(key));
    if (getPoint(key)) return;
    let cancelled = false;
    api<PointAnalysis>("/api/viability/point", post({ ...point, sector: profile.sector, brand: profile.brand || null }))
      .then((d) => {
        if (cancelled) return;
        setData(d);
        putPoint(key, d);
      })
      .catch((e: Error) => !cancelled && setError(e.message));
    return () => {
      cancelled = true;
    };
  }, [api, point, profile.sector, profile.brand]);
  return { data, error, loading: !data && !error };
}

/** Analysis of the clicked point: score and factors, flood scenarios, finances and competition. */
export default function ZonePanel({ profile, sectorLabel, point, areaScore, floodLevel, onFloodLevel, onClose }: Props) {
  const { data, error, loading } = usePointAnalysis(profile, point);
  const [floodOpen, setFloodOpen] = useState(false);
  const reason = data && pointReason(data);

  return (
    <aside className="zone-panel" aria-label="Area analysis">
      <header className="zone-head">
        <div>
          <span className="eyebrow">
            {profile.brand || "New brand"} · {sectorLabel}
          </span>
          <h2>{data?.municipality ?? "Analyzing area…"}</h2>
          <span className="muted small mono">
            {point.lat.toFixed(5)}, {point.lng.toFixed(5)}
          </span>
        </div>
        <button type="button" className="icon-btn" aria-label="Close panel" onClick={onClose}>
          ✕
        </button>
      </header>

      {loading && (
        <div className="zone-loading">
          <span className="spinner" /> Querying Locatan and OpenStreetMap…
        </div>
      )}
      {error && <p className="panel-error">{error}</p>}

      {data && (
        <>
          <section className="score-card">
            <ScoreRing score={data.score} />
            <div className="score-meta">
              <span className="score-label">Viability score</span>
              <strong style={{ color: scoreCss(displayScore(data.score)) }}>{data.verdict}</strong>
              <span className="muted small">ExpandIA score · {sectorLabel.toLowerCase()}</span>
              {areaScore != null && Math.abs(areaScore - data.score) >= AREA_GAP && (
                <span className="muted small">
                  Map color = area average ({areaScore}). This exact point scores {data.score}
                  {reason ? `: ${reason}` : ""}.
                </span>
              )}
              {data.estimated && <span className="tag tag-warn">Includes estimated reference values</span>}
            </div>
          </section>

          <section className="factor-list">
            {data.factors.map((f) => (
              <div key={f.key} className="factor" title={`Source: ${f.source}`}>
                <div className="factor-top">
                  <span className="factor-icon">{ICON[f.key]}</span>
                  <span className="factor-label">{f.label}</span>
                  <span className="factor-weight">{Math.round(f.weight * 100)} %</span>
                </div>
                <div className="factor-value">{f.display}</div>
                <div className="factor-bar">
                  <div style={{ width: `${Math.round(f.score * 100)}%`, background: scoreCss(f.score * 100) }} />
                </div>
                {f.estimated && (
                  <div className="factor-meta">
                    <span className="tag tag-warn">Estimated</span>
                  </div>
                )}
              </div>
            ))}
          </section>

          <section className="collapsible">
            <button type="button" className="collapsible-head" aria-expanded={floodOpen} onClick={() => setFloodOpen((o) => !o)}>
              <span>River flood scenarios</span>
              <span className="muted small">{floodOpen ? "Hide" : data.factors.find((f) => f.key === "flood")?.display}</span>
            </button>
            {floodOpen && (
              <div className="collapsible-body">
                <div className="depths">
                  {FLOOD_SCENARIOS.map((s, i) => (
                    <div key={s.id} className="depth">
                      <span style={{ color: s.color }}>{s.id}</span>
                      <strong>{data.flood_depths_m[i] != null ? `${nf.format(data.flood_depths_m[i]!)} m` : "No depth"}</strong>
                      <small>{s.annual}/year</small>
                    </div>
                  ))}
                </div>
                <input
                  type="range"
                  min={0}
                  max={3}
                  step={0.01}
                  value={floodLevel}
                  onChange={(e) => onFloodLevel(Number(e.target.value))}
                  aria-label="Flood level on the map"
                />
                <div className="stage-ticks">
                  {["Channel", ...FLOOD_SCENARIOS.map((s) => s.id)].map((t, i) => (
                    <button key={t} type="button" className={Math.round(floodLevel) === i ? "active" : ""} onClick={() => onFloodLevel(i)}>
                      {t}
                    </button>
                  ))}
                </div>
              </div>
            )}
          </section>

          <section className="money-card">
            <div className="section-row">
              <h3>Footfall &amp; financial estimate</h3>
              <span className={`verdict-tag v-${data.financial_verdict}`}>{VERDICT_LABEL[data.financial_verdict]}</span>
            </div>
            <div className="kpi-grid">
              <Kpi label="Annual ROI" className={data.financial.roi_annual_pct < 0 ? "roi-neg" : "roi-pos"}>
                {data.financial.roi_annual_pct > 0 ? "+" : ""}
                {nf.format(data.financial.roi_annual_pct)}%
              </Kpi>
              <Kpi label="Payback">
                {data.financial.payback_months != null ? `${data.financial.payback_months} months` : "Not profitable"}
              </Kpi>
              <Kpi label="Footfall index">{data.location.footfall_index}/100</Kpi>
              <Kpi label="Nearest competitor" className="kpi-small">
                {data.location.nearest_competitor_text}
              </Kpi>
            </div>
            <p className="muted small">
              {ENVIRONMENT[data.location.environment]}
              {data.location.difficult_access && " · difficult access"}
              {data.location.cannibalization && " · own location < 600 m (cannibalization)"}
            </p>
            {data.location.access_reasons.length > 0 && (
              <ul className="reasons">
                {data.location.access_reasons.map((r) => (
                  <li key={r}>{r}</li>
                ))}
              </ul>
            )}
          </section>

          <section className="competition">
            <h3>Competition and own locations</h3>
            <div className="kpi-grid">
              <Kpi label="Competitors within 1 km">{data.competition.competitors_1km}</Kpi>
              <Kpi label="Usual for this activity">
                {data.competition.expected_1km != null ? `≈ ${Math.max(1, Math.round(data.competition.expected_1km))}` : "—"}
              </Kpi>
              <Kpi label="Nearest own location">
                {data.competition.nearest_own_km != null ? `${nf.format(data.competition.nearest_own_km)} km` : "—"}
              </Kpi>
            </div>
            {data.nearby.length > 0 && (
              <>
                <h4 className="nearby-title">
                  Nearby businesses ({data.nearby.length}
                  {data.nearby.length > NEARBY_SHOWN ? `, closest ${NEARBY_SHOWN} shown` : ""})
                </h4>
                <ul className="nearby">
                  {data.nearby.slice(0, NEARBY_SHOWN).map((p) => (
                    <li key={p.osm_id}>
                      <span className={`dot dot-${p.kind}`} />
                      <span className="nearby-name">{p.name ?? p.brand ?? (p.kind === "own" ? "Own location" : "Competitor")}</span>
                      <span className="muted small">{p.kind === "own" ? "yours" : "competitor"}</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </section>

          {data.error && <footer className="panel-sources">Locatan: {data.error}</footer>}
        </>
      )}
    </aside>
  );
}
