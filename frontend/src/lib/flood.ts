/**
 * Official MITECO (SNCZI) flood zones, served by the backend tile proxy. A return period T is a
 * flood with a 1/T chance every year.
 */
type FloodPeriod = "T10" | "T100" | "T500";

export const FLOOD_SCENARIOS: { id: FloodPeriod; annual: string; color: string; tint: string }[] = [
  { id: "T10", annual: "10%", color: "#ef4444", tint: "rgba(153, 27, 27, 0.85)" },
  { id: "T100", annual: "1%", color: "#f97316", tint: "rgba(239, 68, 68, 0.7)" },
  { id: "T500", annual: "0.2%", color: "#facc15", tint: "rgba(249, 115, 22, 0.55)" },
];

export const FLOOD_TILE_SIZE = 512;

export const floodTileUrl = (apiUrl: string, period: FloodPeriod) =>
  `${apiUrl}/api/tiles/flood/${period}/{z}/{x}/{y}`;

const TINT_PX = 1024;
const TILES_ACROSS = 4;
const tiles = new Map<string, Promise<ImageBitmap | null>>();

function loadTile(url: string, token: string): Promise<ImageBitmap | null> {
  let p = tiles.get(url);
  if (!p) {
    p = fetch(url, { headers: { Authorization: `Bearer ${token}` } })
      .then(async (r) => (r.ok ? createImageBitmap(await r.blob()) : null))
      .catch(() => null);
    tiles.set(url, p);
    p.then((b) => b ?? tiles.delete(url));
  }
  return p;
}

/**
 * The flood zones inside `bounds` as one canvas, recolored by scenario (T10 on top), to be drawn
 * into the heatmap image so they are clipped by the same circle.
 */
export async function buildFloodTint(
  apiUrl: string,
  token: string,
  [w, s, e, n]: [number, number, number, number],
): Promise<HTMLCanvasElement> {
  const z = Math.max(8, Math.min(15, Math.floor(Math.log2((360 * TILES_ACROSS) / Math.max(e - w, n - s)))));
  const tileX = (lng: number) => ((lng + 180) / 360) * 2 ** z;
  const tileY = (lat: number) => {
    const r = (lat * Math.PI) / 180;
    return ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * 2 ** z;
  };
  const lngOf = (x: number) => (x / 2 ** z) * 360 - 180;
  const latOf = (y: number) => (180 / Math.PI) * Math.atan(Math.sinh(Math.PI - (2 * Math.PI * y) / 2 ** z));
  // The heatmap image is stretched linearly in degrees between its corners, so tiles are too.
  const px = (lng: number) => ((lng - w) / (e - w)) * TINT_PX;
  const py = (lat: number) => ((n - lat) / (n - s)) * TINT_PX;

  const out = document.createElement("canvas");
  out.width = out.height = TINT_PX;
  for (const { id, tint } of [...FLOOD_SCENARIOS].reverse()) {
    const layer = document.createElement("canvas");
    layer.width = layer.height = TINT_PX;
    const ctx = layer.getContext("2d")!;
    const jobs: Promise<void>[] = [];
    for (let x = Math.floor(tileX(w)); x <= Math.floor(tileX(e)); x++) {
      for (let y = Math.floor(tileY(n)); y <= Math.floor(tileY(s)); y++) {
        const url = `${apiUrl}/api/tiles/flood/${id}/${z}/${x}/${y}`;
        jobs.push(
          loadTile(url, token).then((bmp) => {
            if (!bmp) return;
            const [l, r, t, b] = [px(lngOf(x)), px(lngOf(x + 1)), py(latOf(y)), py(latOf(y + 1))];
            ctx.drawImage(bmp, l, t, r - l, b - t);
          }),
        );
      }
    }
    await Promise.all(jobs);
    ctx.globalCompositeOperation = "source-in";
    ctx.fillStyle = tint;
    ctx.fillRect(0, 0, TINT_PX, TINT_PX);
    out.getContext("2d")!.drawImage(layer, 0, 0);
  }
  return out;
}
