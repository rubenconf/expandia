import { useState } from "react";

import type { ServiceStatus } from "../api";

const time = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" });

/** Which external services are failing and what stops working, so a broken feature is explained. */
export default function ServiceAlert({ failing }: { failing: ServiceStatus[] }) {
  // Dismissed until the set of failures changes.
  const key = failing.map((s) => `${s.id}:${s.message}`).join("|");
  const [dismissed, setDismissed] = useState<string | null>(null);
  if (!failing.length || dismissed === key) return null;

  return (
    <section className="service-alert" role="alert" aria-label="Services with errors">
      <header>
        <strong>
          {failing.length === 1 ? "A service is not working" : `${failing.length} services are not working`}
        </strong>
        <button type="button" className="icon-btn" aria-label="Hide" onClick={() => setDismissed(key)}>
          ✕
        </button>
      </header>
      <ul>
        {failing.map((s) => (
          <li key={s.id}>
            <span className="service-dot" />
            <div>
              <div className="service-name">
                {s.name}
                <span className="service-reason">{s.message}</span>
              </div>
              <div className="service-impact">
                Affected: {s.feature}
                {s.since != null && ` · since ${time.format(s.since)}`}
              </div>
            </div>
          </li>
        ))}
      </ul>
      <p className="service-note">The rest of the map keeps working with the data it already has.</p>
    </section>
  );
}
