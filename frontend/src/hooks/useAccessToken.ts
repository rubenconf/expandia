import { useEffect, useState } from "react";

import { useSession } from "../session";

/** The Auth0 access token, refreshed periodically, for requests Mapbox makes on its own (tiles). */
export function useAccessToken(): string | null {
  const { getToken } = useSession();
  const [token, setToken] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    const refresh = () =>
      getToken()
        .then((t) => !cancelled && setToken(t))
        .catch(() => undefined);
    void refresh();
    const id = setInterval(refresh, 20 * 60 * 1000);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, [getToken]);
  return token;
}
