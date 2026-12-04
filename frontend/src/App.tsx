import { Suspense, lazy, useEffect, useState } from "react";

import { useApi, type Sector } from "./api";
import Landing from "./components/Landing";
import Onboarding from "./components/Onboarding";
import { loadProfile, saveProfile, type Profile } from "./lib/profile";
import { useSession } from "./session";

// Mapbox is large: the landing page and onboarding load without it.
const loadMap = () => import("./components/ExpansionMap");
const ExpansionMap = lazy(loadMap);

function AuthenticatedApp() {
  const api = useApi();
  const { user } = useSession();
  const [sectors, setSectors] = useState<Sector[] | null>(null);
  const [sectorsError, setSectorsError] = useState<string | null>(null);
  const [profile, setProfile] = useState<Profile | null>(() => loadProfile(user?.sub));
  const [editing, setEditing] = useState(false);

  // Signed in: download the map while the user picks a brand.
  useEffect(() => void loadMap(), []);

  useEffect(() => {
    let cancelled = false;
    api<Sector[]>("/api/sectors")
      .then((s) => !cancelled && setSectors(s))
      .catch((e: Error) => !cancelled && setSectorsError(e.message));
    return () => {
      cancelled = true;
    };
  }, [api]);

  const sector = profile && sectors?.find((s) => s.id === profile.sector);
  const showOnboarding = !profile || editing || (sectors !== null && !sector);

  return (
    <>
      {profile && sector && (
        <Suspense fallback={<main className="fullscreen-center">Loading map…</main>}>
          <ExpansionMap profile={profile} sector={sector} onEditProfile={() => setEditing(true)} />
        </Suspense>
      )}
      {showOnboarding && (
        <Onboarding
          sectors={sectors}
          error={sectorsError}
          initial={profile}
          userName={user?.given_name ?? user?.nickname}
          onCancel={profile && sector ? () => setEditing(false) : undefined}
          onDone={(p) => {
            saveProfile(user?.sub, p);
            setProfile(p);
            setEditing(false);
          }}
        />
      )}
    </>
  );
}

export default function App() {
  const { isLoading, isAuthenticated, error } = useSession();

  if (isLoading) {
    return <main className="fullscreen-center">Loading…</main>;
  }

  if (error) {
    return (
      <main className="fullscreen-center">
        <p className="auth-error">Authentication error: {error.message}</p>
      </main>
    );
  }

  if (!isAuthenticated) {
    return <Landing />;
  }

  return <AuthenticatedApp />;
}
