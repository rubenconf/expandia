import { useState } from "react";

import type { Profile } from "../lib/profile";
import type { HeatStatus } from "../map/useHeatmap";
import { useSession } from "../session";

type Toggle = [label: string, on: boolean, set: (update: (on: boolean) => boolean) => void];

type Props = {
  profile: Profile;
  sectorLabel: string;
  status: HeatStatus;
  waterNotice: boolean;
  toggles: Toggle[];
  onEditProfile: () => void;
};

function HeatStatusPill({ status, water }: { status: HeatStatus; water: boolean }) {
  return (
    <div className="topbar-status">
      {status.loading && (
        <span className="status-pill">
          <span className="spinner" /> {status.cells ? `Completing area · ${status.cells} cells` : "Analyzing area…"}
        </span>
      )}
      {!status.loading && status.error && <span className="status-pill error">{status.error}</span>}
      {water && <span className="status-pill error">That's water — you can't open a business there</span>}
    </div>
  );
}

/** Brand, profile, loading status, layer toggles and the account menu. */
export default function TopBar({ profile, sectorLabel, status, waterNotice, toggles, onEditProfile }: Props) {
  const { logout, user } = useSession();
  const [menuOpen, setMenuOpen] = useState(false);
  return (
    <header className="topbar">
      <div className="topbar-brand">
        <img className="brand-logo" src="/logo.png" alt="" />
        <strong>ExpandIA</strong>
        <span className="muted">Location Intelligence</span>
      </div>
      <button type="button" className="profile-chip" onClick={onEditProfile} title="Change brand or sector">
        <span className="profile-brand">{profile.brand || "New brand"}</span>
        <span className="profile-sector">{sectorLabel}</span>
        <span className="muted">✎</span>
      </button>
      <HeatStatusPill status={status} water={waterNotice} />
      <div className="topbar-toggles">
        {toggles.map(([label, on, set]) => (
          <button key={label} type="button" className={`toggle ${on ? "on" : ""}`} onClick={() => set((v) => !v)}>
            {label}
          </button>
        ))}
        <div className="menu-wrap">
          <button type="button" className="avatar" aria-label="User menu" onClick={() => setMenuOpen((o) => !o)}>
            {(user?.name ?? user?.email ?? "?").slice(0, 1).toUpperCase()}
          </button>
          {menuOpen && (
            <div className="menu" role="menu">
              <div className="menu-user muted small">{user?.email ?? user?.name}</div>
              <button type="button" role="menuitem" onClick={onEditProfile}>
                Change brand or sector
              </button>
              <button type="button" role="menuitem" onClick={logout}>
                Log out
              </button>
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
