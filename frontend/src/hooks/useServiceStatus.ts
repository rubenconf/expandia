import { useEffect, useState } from "react";

import type { Api, ServiceStatus } from "../api";

const POLL_MS = 60_000;

/**
 * External services that are failing: checked every minute, when the tab gets focus and whenever
 * `recheck` changes.
 */
export function useServiceStatus(api: Api, recheck?: unknown): ServiceStatus[] {
  const [failing, setFailing] = useState<ServiceStatus[]>([]);
  useEffect(() => {
    let cancelled = false;
    const load = () =>
      api<{ services: ServiceStatus[] }>("/api/status")
        .then((s) => !cancelled && setFailing(s.services.filter((x) => x.state === "error")))
        .catch(() => undefined);
    void load();
    const id = setInterval(load, POLL_MS);
    window.addEventListener("focus", load);
    return () => {
      cancelled = true;
      clearInterval(id);
      window.removeEventListener("focus", load);
    };
  }, [api, recheck]);
  return failing;
}
