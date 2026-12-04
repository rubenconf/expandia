<p align="center">
  <img src="frontend/public/logo.png" alt="ExpandIA logo" width="88" />
</p>

<h1 align="center">ExpandIA · Location Intelligence</h1>

<p align="center">
  Where should a business open its next location? A viability map of Catalonia built on official
  data, flood risk and real competition, with an AI advisor that explains the numbers.
</p>

<p align="center">
  🏆 <b>HackEPS winner — MLH challenge "Best Use of TigerData"</b> ·
  <a href="https://devpost.com/software/expandia">Devpost</a>
</p>

![ExpandIA map: viability heatmap, competitors, advisor report and zone analysis](frontend/public/product-map.webp)

## What it does

You pick your brand and sector, then:

- **Map of Catalonia** with each comarca coloured by how many competitors it has.
- **Viability heatmap (0-100)** at 5 km and 1 km, from five factors weighted per sector: income,
  population and activity, price per m², flood risk and competition.
- **Competitors and own locations** from OpenStreetMap, in orange and green, down to the 3D building.
- **Click any point** for each factor with its source, a footfall index, the nearest competitor,
  and an estimate of rent, revenue, ROI and payback with a verdict.
- **AI advisor (Gemini):** ask about the point, or "where should I open a gym in Girona?" to get the
  three best spots pinned on the map. Typed or dictated, and read aloud (ElevenLabs).
- **History per account** in Tiger Data (PostgreSQL + TimescaleDB hypertable).
- **Service alerts** on the map when an external service stops working.

## How the numbers are made

- The **viability score** is ExpandIA's own weighted score, not an official figure. Official flood
  zones lower it (T10 ×0.45, T100 ×0.7, T500 ×0.9).
- The **financial estimate** uses per-sector benchmarks: rent from Locatan (or price per m² × 6.5 %
  yield), catchment population × income × spending share, reduced by competitors and footfall, and
  capped by realistic sales per m². Isolated places are forced to a loss.
- **Gemini only explains.** It gets the computed data as ground truth; code keeps its ROI within ±12
  points of the model and never lets its verdict beat the rules. If Gemini is down, the model
  answers alone.
- Missing data is filled from a reference table of municipalities and labelled **Estimated**.
  Business locations are never invented.

## Run locally

Requirements: Rust 1.88+, Node 22 (or `nix develop`), an Auth0 tenant and a Mapbox public token.

1. **Auth0:** create an API (RS256; its identifier is the audience) and a Single Page Application
   with `http://localhost:5173` as callback, logout and web origin.
2. Copy `backend/.env.example` → `backend/.env` and `frontend/.env.example` → `frontend/.env.local`,
   and fill them in.
3. Start both:

```bash
cd backend && cargo run                     # http://localhost:8080
cd frontend && npm install && npm run dev   # http://localhost:5173
```

Tests: `cargo test` in `backend/`, `npm test` in `frontend/`.

## Run in production

Backend as a container (release build, non-root user, data included):

```bash
docker build -t expandia-api backend
docker run -p 8080:8080 --env-file backend/.env expandia-api
```

Frontend as static files: `npm run build` and serve `frontend/dist/` from any static host or CDN.
Then set `FRONTEND_ORIGIN` and `VITE_API_URL` to the production URLs, and add the production URL to
the Auth0 application. Voice input needs HTTPS.

## API

All endpoints need an Auth0 access token except `/api/health`. Errors are `{ "error": "…" }`.

| Method | Path | |
|---|---|---|
| GET | `/api/health` | Liveness (public) |
| GET | `/api/status` | Which external services are failing, and why |
| GET | `/api/sectors` | Sectors and suggested brands |
| GET | `/api/places` | Own locations and competitors in a bounding box |
| POST | `/api/viability/grid` | Heatmap cells of a circle |
| POST | `/api/viability/point` | Full analysis of a point |
| GET | `/api/regions/geometry` · `/api/regions` | Comarques and competitors in each |
| GET | `/api/tiles/flood/{T10\|T100\|T500}/{z}/{x}/{y}` | MITECO flood zones (proxy) |
| POST | `/api/advisor` | AI advisor for a point, or a town search |
| GET · DELETE | `/api/history` | Saved questions · delete all |
| DELETE | `/api/history/{at}` | Delete one saved question |
| POST | `/api/tts` · `/api/stt` | Read an answer aloud · transcribe a recording |

The advisor and voice endpoints allow 30 requests per minute per user.

## Limitations

- The financial model is an estimate from sector benchmarks, not accounting data.
- Business, footfall and town data cover Catalonia only.
- Locatan currently returns household income for new points; other values outside the included
  data come from the reference table and are marked Estimated.

## Data

© [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors (ODbL) · © Mapbox · Locatan
(INE, Idescat, Registradores, ICGC) · MITECO (SNCZI flood zones).
