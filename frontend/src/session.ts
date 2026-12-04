import { useCallback } from "react";
import { useAuth0, type User } from "@auth0/auth0-react";

type Session = {
  isLoading: boolean;
  isAuthenticated: boolean;
  error?: Error;
  user?: User;
  getToken: () => Promise<string>;
  logout: () => void;
};

/** The Auth0 session in the shape the app uses. */
export function useSession(): Session {
  const auth = useAuth0();
  const { getAccessTokenSilently } = auth;
  // Stable, so hooks that depend on the API client do not re-run on every render.
  const getToken = useCallback(async () => (await getAccessTokenSilently()) ?? "", [getAccessTokenSilently]);
  return {
    isLoading: auth.isLoading,
    isAuthenticated: auth.isAuthenticated,
    error: auth.error,
    user: auth.user,
    getToken,
    logout: () => void auth.logout({ logoutParams: { returnTo: window.location.origin } }),
  };
}
