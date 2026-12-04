import { useCallback, useEffect, useState } from "react";

import { post, type Answer, type Api, type Turn } from "../api";

export type AdvisorView =
  | { kind: "loading"; question: string }
  | { kind: "error"; question: string; error: string }
  | { kind: "answer"; question: string; answer: Answer }
  | { kind: "saved"; turn: Turn };

/** The Gemini advisor and the user's saved questions. */
export function useAdvisor(api: Api, sector: string, brand: string) {
  const [view, setView] = useState<AdvisorView | null>(null);
  const [history, setHistory] = useState<Turn[]>([]);

  const refresh = useCallback(() => {
    api<Turn[]>("/api/history")
      .then(setHistory)
      .catch(() => undefined);
  }, [api]);
  useEffect(refresh, [refresh]);

  /** Without a point the backend only answers questions that name a town. */
  const ask = useCallback(
    async (message: string, point: { lat: number; lng: number } | null): Promise<Answer | null> => {
      const question = message || "Full report";
      setView({ kind: "loading", question });
      try {
        const answer = await api<Answer>(
          "/api/advisor",
          post({ lat: point?.lat ?? null, lng: point?.lng ?? null, sector, brand: brand || null, message }),
        );
        setView({ kind: "answer", question, answer });
        return answer;
      } catch (e) {
        setView({ kind: "error", question, error: (e as Error).message });
        return null;
      } finally {
        refresh();
      }
    },
    [api, sector, brand, refresh],
  );

  /** Deletes one saved question, or all of them with null. Returns how many were removed. */
  const remove = useCallback(
    async (at: number | null) => {
      const path = at == null ? "/api/history" : `/api/history/${at}`;
      const { removed } = await api<{ removed: number }>(path, { method: "DELETE" });
      setView((v) => (at == null || (v?.kind === "saved" && v.turn.at === at) ? null : v));
      refresh();
      return removed;
    },
    [api, refresh],
  );

  return { view, setView, history, ask, remove };
}
