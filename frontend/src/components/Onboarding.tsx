import { useEffect, useMemo, useRef, useState } from "react";

import { useApi, type Sector } from "../api";
import { prefetchGrid } from "../lib/cache";
import { CITIES, cityById, type Profile } from "../lib/profile";
import { HEAT_RADII } from "../map/style";

type Props = {
  sectors: Sector[] | null;
  error: string | null;
  initial: Profile | null;
  userName?: string;
  onDone: (p: Profile) => void;
  onCancel?: () => void;
};

type Suggestion = { brand: string; sector: Sector };

export default function Onboarding({ sectors, error, initial, userName, onDone, onCancel }: Props) {
  const [brand, setBrand] = useState(initial?.brand ?? "");
  const [sector, setSector] = useState<string | null>(initial?.sector ?? null);
  const [city, setCity] = useState(initial?.city ?? "lleida");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const api = useApi();

  // While the user chooses, warm up the starting area's heatmaps (Locatan data does not depend on
  // the sector, so the first sector is used until one is picked).
  useEffect(() => {
    if (!sectors?.length) return;
    // Only complete catalog brands, not every typed letter.
    const b = brand.trim().toLowerCase();
    const known = sectors.flatMap((x) => x.brands).find((x) => x.toLowerCase() === b) ?? null;
    const t = window.setTimeout(() => {
      for (const r of HEAT_RADII) prefetchGrid(api, sector ?? sectors[0].id, known ?? "", cityById(city).center, r);
    }, 500);
    return () => window.clearTimeout(t);
  }, [api, sectors, sector, brand, city]);

  const suggestions = useMemo<Suggestion[]>(() => {
    if (!sectors) return [];
    const q = brand.trim().toLowerCase();
    const all = sectors.flatMap((s) => s.brands.map((b) => ({ brand: b, sector: s })));
    const list = q
      ? all.filter((x) => x.brand.toLowerCase().includes(q))
      : all.filter((x) => !sector || x.sector.id === sector);
    return list.slice(0, 8);
  }, [sectors, brand, sector]);

  const pick = (s: Suggestion) => {
    setBrand(s.brand);
    setSector(s.sector.id);
    setOpen(false);
  };

  const canSubmit = Boolean(sector);

  return (
    <div className="onb-backdrop" role="dialog" aria-modal="true" aria-labelledby="onb-title">
      <form
        className="onb-card"
        onSubmit={(e) => {
          e.preventDefault();
          if (sector) onDone({ brand: brand.trim(), sector, city });
        }}
      >
        <div className="onb-brandmark">
          <img className="brand-logo" src="/logo.png" alt="" />
          ExpandIA <span className="muted">· Location Intelligence</span>
        </div>
        <h1 id="onb-title">Which company or brand are you finding a new location for?</h1>
        <p className="muted">
          {userName ? `Hi, ${userName}. ` : ""}We combine income, population, price per m², flood risk
          and competition to score every area from 0 to 100.
        </p>

        <label className="onb-label" htmlFor="onb-brand">
          Company or brand
        </label>
        <div className="onb-search">
          <input
            id="onb-brand"
            ref={inputRef}
            value={brand}
            autoComplete="off"
            placeholder="E.g. Mercadona, Basic-Fit, Norauto… or your own brand"
            onChange={(e) => {
              setBrand(e.target.value);
              setOpen(true);
              setActive(0);
            }}
            onFocus={() => setOpen(true)}
            onBlur={() => window.setTimeout(() => setOpen(false), 120)}
            onKeyDown={(e) => {
              if (!open || !suggestions.length) return;
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActive((a) => (a + 1) % suggestions.length);
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActive((a) => (a - 1 + suggestions.length) % suggestions.length);
              } else if (e.key === "Enter" && suggestions[active]) {
                e.preventDefault();
                pick(suggestions[active]);
              } else if (e.key === "Escape") {
                setOpen(false);
              }
            }}
          />
          {open && suggestions.length > 0 && (
            <ul className="onb-suggest" role="listbox">
              {suggestions.map((s, i) => (
                <li
                  key={`${s.sector.id}-${s.brand}`}
                  role="option"
                  aria-selected={i === active}
                  className={i === active ? "active" : ""}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    pick(s);
                  }}
                  onMouseEnter={() => setActive(i)}
                >
                  <span>{s.brand}</span>
                  <small>{s.sector.label}</small>
                </li>
              ))}
            </ul>
          )}
        </div>
        <p className="muted small">
          If your brand isn't listed, type it anyway: we look it up in OpenStreetMap to find your
          existing locations and avoid cannibalization.
        </p>

        <span className="onb-label">Sector</span>
        {error && <p className="panel-error">Could not load sectors: {error}</p>}
        {!sectors && !error && <p className="muted">Loading sectors…</p>}
        <div className="onb-sectors">
          {sectors?.map((s) => (
            <button
              key={s.id}
              type="button"
              className={`sector-chip ${sector === s.id ? "active" : ""}`}
              onClick={() => setSector(s.id)}
            >
              {s.label}
            </button>
          ))}
        </div>

        <label className="onb-label" htmlFor="onb-city">
          Starting area
        </label>
        <select id="onb-city" className="onb-select" value={city} onChange={(e) => setCity(e.target.value)}>
          {CITIES.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>

        <div className="onb-actions">
          {onCancel && (
            <button type="button" className="ghost-btn" onClick={onCancel}>
              Cancel
            </button>
          )}
          <button type="submit" className="primary-btn" disabled={!canSubmit}>
            Analyze locations
          </button>
        </div>
      </form>
    </div>
  );
}
