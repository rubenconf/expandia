import type { Grid } from "../api";
import { LEGEND_GRADIENT } from "../lib/heatmap";
import { HEAT_MAX_RADIUS_KM } from "../map/style";
import type { PlacesInfo } from "../map/usePlaces";
import { REGION_GRADIENT, type RegionRange } from "../map/useRegions";

export default function Legend(props: {
  radiusKm: number;
  regions: RegionRange | null;
  places: PlacesInfo | null;
  grid: Grid | null;
  tinted: boolean;
  hint: boolean;
}) {
  const { radiusKm, regions, places, grid, tinted, hint } = props;
  const estimated = grid?.cells.length ? grid.cells.filter((c) => c.estimated).length / grid.cells.length : 0;
  const overview = radiusKm > HEAT_MAX_RADIUS_KM;
  return (
    <div
      className="heat-legend"
      title="Income, population, €/m² and flooding: Locatan · Flood zones: MITECO (SNCZI) · Competition and comarques: OpenStreetMap. The viability score is ExpandIA's own score."
    >
      <div className="heat-legend-title">{overview ? "Competitors per comarca" : `Viability · ${radiusKm} km`}</div>
      {(!overview || regions) && <div className="heat-gradient" style={{ background: overview ? REGION_GRADIENT : LEGEND_GRADIENT }} />}
      <div className="heat-scale">
        {overview ? (
          regions && (
            <>
              <span>{regions.min}</span>
              <span>{regions.max}</span>
            </>
          )
        ) : (
          <>
            <span>Poor</span>
            <span>Neutral</span>
            <span>Optimal</span>
          </>
        )}
      </div>
      {overview && <div className="muted small">Zoom to 5 km for the viability heatmap</div>}
      {places && (
        <div className="legend-places">
          <span>
            <span className="dot dot-own" /> Yours {places.own}
          </span>
          <span>
            <span className="dot dot-competitor" /> Competitors {places.competitors}
          </span>
          {places.error && <span className="muted small">{places.error}</span>}
        </div>
      )}
      {!overview && tinted && <div className="muted small">Red along rivers = flood zones</div>}
      {!overview && estimated > 0 && <div className="muted small">{Math.round(estimated * 100)}% estimated values</div>}
      {hint && <div className="legend-hint">Click any area to see its analysis</div>}
    </div>
  );
}
