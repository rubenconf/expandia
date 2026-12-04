import { useAuth0 } from "@auth0/auth0-react";

/**
 * Public landing page with the sign-in card. Authentication is always Auth0: "Continue with
 * Google" goes straight to the Google connection (no intermediate Auth0 screen), the email
 * options open Auth0 Universal Login (log in or sign up). No credentials are handled here.
 */

const POINTS = [
  {
    title: "Viability score",
    text: "Income, population, price per m², flood risk and competition, weighted per sector into one 0-100 score.",
  },
  {
    title: "Competitors on the map",
    text: "Every competitor and own location from OpenStreetMap, highlighted down to the building.",
  },
  {
    title: "Official flood zones",
    text: "MITECO T10, T100 and T500 zones lower the score and rule out high-risk spots.",
  },
  {
    title: "Financial estimate",
    text: "Footfall, rent and catchment become ROI, payback and a verdict that Gemini explains.",
  },
];

const SOURCES = ["Locatan", "INE", "Idescat", "Registradores", "MITECO", "OpenStreetMap"];

function GoogleIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 48 48" aria-hidden="true">
      <path
        fill="#FFC107"
        d="M43.6 20.5H42V20H24v8h11.3C33.7 32.7 29.2 36 24 36c-6.6 0-12-5.4-12-12s5.4-12 12-12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 12.9 4 4 12.9 4 24s8.9 20 20 20 20-8.9 20-20c0-1.3-.1-2.4-.4-3.5z"
      />
      <path
        fill="#FF3D00"
        d="M6.3 14.7l6.6 4.8C14.7 15.1 19 12 24 12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 16.3 4 9.7 8.3 6.3 14.7z"
      />
      <path
        fill="#4CAF50"
        d="M24 44c5.2 0 9.9-2 13.4-5.2l-6.2-5.2C29.2 35.1 26.7 36 24 36c-5.2 0-9.6-3.3-11.3-8l-6.5 5C9.5 39.6 16.2 44 24 44z"
      />
      <path
        fill="#1976D2"
        d="M43.6 20.5H42V20H24v8h11.3c-.8 2.2-2.2 4.2-4.1 5.6l6.2 5.2C37 39.2 44 34 44 24c0-1.3-.1-2.4-.4-3.5z"
      />
    </svg>
  );
}

export default function Landing() {
  const { loginWithRedirect } = useAuth0();

  return (
    <main className="landing">
      <div className="landing-glow" aria-hidden="true" />
      <div className="award-ribbon">
        <a
          className="award-band"
          href="https://devpost.com/software/expandia"
          target="_blank"
          rel="noopener noreferrer"
          aria-label="HackEPS winner, MLH challenge Best Use of TigerData: see the project on Devpost"
        >
          <span className="award-kicker">HackEPS Winner</span>
          <strong className="award-title">Best Use of TigerData</strong>
          <span className="award-sub">MLH Challenge</span>
        </a>
      </div>
      <header className="landing-nav">
        <div className="onb-brandmark">
          <img className="brand-logo" src="/logo.png" alt="" />
          ExpandIA <span className="muted">· Location Intelligence</span>
        </div>
      </header>

      <section className="landing-hero">
        <div className="landing-copy">
          <span className="landing-eyebrow">Business expansion · Catalonia</span>
          <h1>
            Decide where to open
            <br />
            <span className="landing-accent">your next location.</span>
          </h1>
          <p className="landing-lead">
            ExpandIA scores every street for your brand and sector using official socioeconomic
            data, flood risk and real competition, so you open where the market is, not where
            it is crowded.
          </p>
        </div>

        <div className="landing-auth-wrap">
          <div className="landing-auth" role="region" aria-label="Sign in">
            <div className="landing-auth-head">
              <img className="brand-logo" src="/logo.png" alt="" />
              <h2>Welcome to ExpandIA</h2>
              <p className="muted">Sign in to open your expansion map.</p>
            </div>
            <button
              type="button"
              className="auth-btn auth-google"
              onClick={() =>
                loginWithRedirect({ authorizationParams: { connection: "google-oauth2" } })
              }
            >
              <GoogleIcon />
              Continue with Google
            </button>
            <div className="auth-divider">
              <span>or</span>
            </div>
            <button type="button" className="primary-btn wide" onClick={() => loginWithRedirect()}>
              Log in with email
            </button>
            <button
              type="button"
              className="auth-btn"
              onClick={() => loginWithRedirect({ authorizationParams: { screen_hint: "signup" } })}
            >
              Create an account
            </button>
            <p className="auth-secured">
              <span aria-hidden="true">🔒</span> Secured by Auth0
            </p>
          </div>
        </div>
      </section>

      <section className="landing-showcase" aria-label="The expansion map">
        <figure className="landing-shot">
          <img
            src="/product-map.webp"
            width={1920}
            height={1080}
            alt="ExpandIA map of Vilanova i la Geltrú: viability heatmap, competitors, the advisor report and the zone analysis panel"
          />
        </figure>
        <ul className="landing-points">
          {POINTS.map((p) => (
            <li key={p.title}>
              <strong>{p.title}</strong>
              <p>{p.text}</p>
            </li>
          ))}
        </ul>
      </section>

      <footer className="landing-sources">
        <span>Built on data from</span>
        {SOURCES.map((s) => (
          <span key={s} className="landing-source">
            {s}
          </span>
        ))}
      </footer>
    </main>
  );
}
