import { useCallback } from "react";

import { useSession } from "./session";

export const API_URL = import.meta.env.VITE_API_URL ?? "http://localhost:8080";

/** Authenticated fetch against the backend: JSON responses are parsed, anything else is a Blob. */
export function useApi() {
  const { getToken } = useSession();
  return useCallback(
    async <T,>(path: string, init: RequestInit = {}): Promise<T> => {
      const token = await getToken();
      const res = await fetch(`${API_URL}${path}`, {
        ...init,
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${token}`,
          ...init.headers,
        },
      });
      if (!res.ok) {
        const body = await res.json().catch(() => ({}));
        throw new Error(body.error ?? `HTTP ${res.status}`);
      }
      const type = res.headers.get("Content-Type") ?? "";
      return (type.includes("json") ? res.json() : res.blob()) as Promise<T>;
    },
    [getToken],
  );
}

export type Api = ReturnType<typeof useApi>;

export const post = (body: unknown): RequestInit => ({
  method: "POST",
  body: JSON.stringify(body),
});

export type Sector = {
  id: string;
  label: string;
  brands: string[];
};

export type Place = {
  osm_id: string;
  lat: number;
  lng: number;
  name: string | null;
  brand: string | null;
  kind: "own" | "competitor";
  category: string | null;
};

type FloodLevel = "t10" | "t100" | "t500" | "none" | "unknown";

type GridCell = {
  /** Row 0 is the southernmost, column 0 the westernmost. */
  row: number;
  col: number;
  lat: number;
  lng: number;
  score: number;
  estimated: boolean;
};

export type Grid = {
  step: number;
  rows: number;
  cols: number;
  /** [west, south, east, north] */
  bounds: [number, number, number, number];
  /** [lng, lat] */
  center: [number, number];
  radius_km: number;
  cells: GridCell[];
  /** Some cells are still downloading: ask again. */
  pending: boolean;
  error: string | null;
};

export type Factor = {
  key: "income" | "population" | "price" | "flood" | "competition";
  label: string;
  display: string;
  score: number;
  weight: number;
  source: string;
  estimated: boolean;
  note: string | null;
};

export type Verdict = "HIGH_PROFITABILITY" | "VIABLE_WITH_CAUTION" | "NOT_RECOMMENDED";

export const VERDICT_LABEL: Record<Verdict, string> = {
  HIGH_PROFITABILITY: "High profitability",
  VIABLE_WITH_CAUTION: "Viable with caution",
  NOT_RECOMMENDED: "Not recommended",
};

export type PointAnalysis = {
  lat: number;
  lng: number;
  score: number;
  verdict: string;
  flood: FloodLevel;
  flood_depths_m: [number | null, number | null, number | null];
  municipality: string | null;
  competition: {
    competitors_1km: number;
    /** Usual number of competitors within 1 km for this area's activity. */
    expected_1km: number | null;
    nearest_own_km: number | null;
  };
  factors: Factor[];
  estimated: boolean;
  location: {
    footfall_index: number;
    difficult_access: boolean;
    environment: "urban" | "suburban" | "rural" | "isolated" | "mountain";
    access_reasons: string[];
    cannibalization: boolean;
    nearest_competitor_text: string;
  };
  financial: {
    roi_annual_pct: number;
    payback_months: number | null;
  };
  financial_verdict: Verdict;
  /** Businesses within 2 km, nearest first. */
  nearby: Place[];
  error: string | null;
};

export type Candidate = {
  lat: number;
  lng: number;
  score: number;
  verdict: Verdict;
  roi: number;
  paybackMonths: number | null;
  footfall: number;
  competitors1km: number;
  nearestCompetitor: string;
};

export type Answer = {
  question: string | null;
  answer: string;
  /** false for questions unrelated to the location or business expansion. */
  inScope: boolean;
  /** No point selected and no town named: `answer` asks for one. */
  needsLocation: boolean;
  verdict: Verdict | null;
  roi: number | null;
  paybackMonths: number | null;
  footfall: number | null;
  nearestCompetitor: string | null;
  explanation: string;
  ai: boolean;
  aiError: string | null;
  search: {
    town: string | null;
    sector: string;
    sectorId: string;
    lat: number;
    lng: number;
    radiusKm: number;
    cellsScored: number;
    cellsPending: number;
  } | null;
  candidates: Candidate[];
};

export type Turn = {
  /** Unix ms, also the id. */
  at: number;
  question: string;
  answer: string;
  sector: string;
  verdict: Verdict | null;
  roi: number | null;
  footfall: number | null;
  lat: number | null;
  lng: number | null;
};

export type ServiceStatus = {
  id: "gemini" | "elevenlabs" | "database" | "locatan";
  name: string;
  /** What stops working while it fails. */
  feature: string;
  state: "ok" | "error" | "off";
  message: string | null;
  /** Unix ms of the failure. */
  since: number | null;
};
