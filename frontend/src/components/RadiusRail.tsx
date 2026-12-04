import { CATALONIA_KM, RADII } from "../map/style";

type Props = { radiusKm: number; onPick: (km: number) => void };

/** Analysis radius, widest first: Full (whole Catalonia), 10, 5 and 1 km. */
export default function RadiusRail({ radiusKm, onPick }: Props) {
  return (
    <nav className="radius-rail" aria-label="Analysis radius">
      <span className="radius-title">Radius</span>
      {RADII.map((km) => (
        <button
          key={km}
          type="button"
          className={`radius-btn ${radiusKm === km ? "active" : ""}`}
          aria-pressed={radiusKm === km}
          onClick={() => onPick(km)}
        >
          {km === CATALONIA_KM ? (
            <span className="radius-all">Full</span>
          ) : (
            <>
              {km}
              <small>km</small>
            </>
          )}
        </button>
      ))}
    </nav>
  );
}
