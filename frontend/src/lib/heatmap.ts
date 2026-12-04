/**
 * Renders a viability grid as one image: one pixel per cell, upscaled with smoothing, blurred and
 * clipped by a soft circular mask, with the flood tint on top and water cut out.
 */
import type { Grid } from "../api";
import { isWater, type WaterPolygon } from "./water";

type RGB = [number, number, number];

/** Red → orange → yellow → lime → green, with a narrow yellow band. */
const STOPS: [number, RGB][] = [
  [0, [153, 27, 27]],
  [22, [220, 38, 38]],
  [40, [249, 115, 22]],
  [50, [250, 204, 21]],
  [60, [163, 230, 53]],
  [78, [22, 163, 74]],
  [100, [20, 110, 60]],
];

function scoreColor(score: number): RGB {
  const s = Math.max(0, Math.min(100, score));
  for (let i = 1; i < STOPS.length; i++) {
    const [s0, c0] = STOPS[i - 1];
    const [s1, c1] = STOPS[i];
    if (s <= s1) {
      const t = (s - s0) / (s1 - s0);
      return c0.map((v, k) => Math.round(v + (c1[k] - v) * t)) as RGB;
    }
  }
  return STOPS[STOPS.length - 1][1];
}

export function scoreCss(score: number): string {
  return `rgb(${scoreColor(score).join(", ")})`;
}

export const LEGEND_GRADIENT = `linear-gradient(90deg, ${STOPS.map(
  ([s, c]) => `rgb(${c.join(",")}) ${s}%`,
).join(", ")})`;

/**
 * Fixed color scale: scores are stretched from [28, 68] to 0-100 for contrast, so 42 (where
 * "Neutral" starts in the backend) is orange, 50 yellow and 58 ("Optimal") green.
 */
export function displayScore(score: number): number {
  return Math.max(0, Math.min(100, ((score - 28) / 40) * 100));
}

const SCALE = 32;
const BLUR = 0.14;

export function renderHeatmap(grid: Grid, water: WaterPolygon[], tint: HTMLCanvasElement | null): string {
  const { rows, cols, step, bounds, center, radius_km } = grid;
  const [w, s, e, n] = bounds;
  const [clng, clat] = center;
  const cells = grid.cells.filter((c) => !isWater(c.lng, c.lat, water));

  const scores: (number | null)[] = new Array(rows * cols).fill(null);
  for (const c of cells) scores[c.row * cols + c.col] = displayScore(c.score);

  // Cells outside the circle borrow the nearest cell's color so the blur does not darken the
  // edge. While data is still downloading, missing cells inside the circle stay transparent.
  const kmLng = 111 * Math.cos((clat * Math.PI) / 180);
  const insideCircle = (row: number, col: number) =>
    Math.hypot((s + (row + 0.5) * step - clat) * 111, (w + (col + 0.5) * step - clng) * kmLng) <=
    radius_km + step * 111 * 0.75;

  const small = document.createElement("canvas");
  small.width = cols;
  small.height = rows;
  const sctx = small.getContext("2d")!;
  const img = sctx.createImageData(cols, rows);
  scores.forEach((score, i) => {
    const row = Math.floor(i / cols);
    const col = i % cols;
    let value = score;
    if (value === null) {
      let best = Infinity;
      for (const c of cells) {
        const d = (c.row - row) ** 2 + (c.col - col) ** 2;
        if (d < best) {
          best = d;
          value = displayScore(c.score);
        }
      }
    }
    const o = ((rows - 1 - row) * cols + col) * 4;
    const [r, g, b] = scoreColor(value ?? 50);
    img.data.set([r, g, b, score === null && grid.pending && insideCircle(row, col) ? 0 : 255], o);
  });
  sctx.putImageData(img, 0, 0);

  const W = cols * SCALE;
  const H = rows * SCALE;
  const big = document.createElement("canvas");
  big.width = W;
  big.height = H;
  const ctx = big.getContext("2d")!;
  ctx.imageSmoothingQuality = "high";
  ctx.filter = `blur(${Math.round(SCALE * BLUR)}px)`;
  ctx.drawImage(small, -SCALE / 2, -SCALE / 2, W + SCALE, H + SCALE);
  ctx.filter = "none";
  if (tint) ctx.drawImage(tint, 0, 0, W, H);

  // Circular mask (an ellipse in degrees) with a soft edge.
  const px = (lng: number) => ((lng - w) / (e - w)) * W;
  const py = (lat: number) => ((n - lat) / (n - s)) * H;
  const rLng = radius_km / (111 * Math.max(0.2, Math.cos((clat * Math.PI) / 180)));
  const rx = (rLng / (e - w)) * W;
  const ry = (radius_km / 111 / (n - s)) * H;
  ctx.save();
  ctx.globalCompositeOperation = "destination-in";
  ctx.translate(px(clng), py(clat));
  ctx.scale(rx, ry);
  const mask = ctx.createRadialGradient(0, 0, 0, 0, 0, 1);
  mask.addColorStop(0.82, "rgba(0,0,0,1)");
  mask.addColorStop(0.85, "rgba(0,0,0,0.45)");
  mask.addColorStop(1, "rgba(0,0,0,0)");
  ctx.fillStyle = mask;
  ctx.fillRect(-px(clng) / rx - 1, -py(clat) / ry - 1, W / rx + 2, H / ry + 2);
  ctx.restore();

  // Exact coastline cut-out; islands (holes) stay painted.
  ctx.globalCompositeOperation = "destination-out";
  for (const poly of water) {
    ctx.beginPath();
    for (const ring of [poly.outer, ...poly.holes]) {
      ring.forEach(([x, y], i) => (i ? ctx.lineTo(px(x), py(y)) : ctx.moveTo(px(x), py(y))));
      ctx.closePath();
    }
    ctx.fill("evenodd");
  }
  return big.toDataURL("image/png");
}

/** Image corners in Mapbox order: NW, NE, SE, SW. */
export function imageCorners([w, s, e, n]: Grid["bounds"]): [[number, number], [number, number], [number, number], [number, number]] {
  return [
    [w, n],
    [e, n],
    [e, s],
    [w, s],
  ];
}

/** [[west, south], [east, north]] of the circle of radius `km` around [lng, lat]. */
export function circleBounds(lng: number, lat: number, km: number): [[number, number], [number, number]] {
  const dLat = km / 111;
  const dLng = km / (111 * Math.max(0.2, Math.cos((lat * Math.PI) / 180)));
  return [
    [lng - dLng, lat - dLat],
    [lng + dLng, lat + dLat],
  ];
}
