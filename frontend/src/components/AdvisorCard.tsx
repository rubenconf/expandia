import { VERDICT_LABEL, type Answer, type Candidate, type Verdict } from "../api";
import type { AdvisorView } from "../hooks/useAdvisor";
import { useTts } from "../hooks/useTts";

const signed = (v: number) => `${v > 0 ? "+" : ""}${v}%`;
const months = (m: number | null) => (m == null ? "Not profitable" : `${m} mo`);

function speechOf(a: Answer): string {
  if (!a.verdict || !a.inScope) return a.answer;
  const payback = a.paybackMonths == null ? "not profitable" : `${a.paybackMonths} months`;
  return [
    a.question ? a.answer : "",
    `${VERDICT_LABEL[a.verdict]}. Annual ROI ${a.roi} percent. Payback ${payback}.`,
    a.explanation,
  ].join(" ");
}

function Summary({ verdict, roi, payback, footfall }: { verdict: Verdict; roi: number; payback: number | null; footfall: number | null }) {
  return (
    <>
      <span className={`verdict-tag v-${verdict}`}>{VERDICT_LABEL[verdict]}</span>
      <div className="advisor-kpis">
        <div>
          <span>ROI</span>
          <strong className={roi < 0 ? "roi-neg" : "roi-pos"}>{signed(roi)}</strong>
        </div>
        <div>
          <span>Payback</span>
          <strong>{months(payback)}</strong>
        </div>
        {footfall != null && (
          <div>
            <span>Footfall</span>
            <strong>{footfall}/100</strong>
          </div>
        )}
      </div>
    </>
  );
}

function Candidates({ answer, onPick, profileSector }: { answer: Answer; onPick: (c: Candidate) => void; profileSector: string }) {
  return (
    <>
      <p className="advisor-subhead">Candidates · tap to see on the map</p>
      <ol className="advisor-cands">
        {answer.candidates.map((c, i) => (
          <li key={`${c.lat},${c.lng}`}>
            <button type="button" onClick={() => onPick(c)}>
              <span className="cand-num">{i + 1}</span>
              <span className="cand-body">
                <span>
                  Score {c.score} · <span className={c.roi < 0 ? "roi-neg" : "roi-pos"}>ROI {signed(c.roi)}</span> ·
                  footfall {c.footfall}
                </span>
                <span className="muted">
                  {c.competitors1km} competitors in 1 km · nearest {c.nearestCompetitor}
                </span>
              </span>
            </button>
          </li>
        ))}
      </ol>
      {answer.search && answer.search.sectorId !== profileSector && (
        <p className="muted small">
          The heatmap and zone panel show your profile sector. Change it in the menu to see {answer.search.sector}.
        </p>
      )}
    </>
  );
}

type Props = {
  view: AdvisorView;
  profileSector: string;
  onClose: () => void;
  onPickCandidate: (c: Candidate) => void;
};

/** The advisor's answer, below the radius menu. */
export default function AdvisorCard({ view, profileSector, onClose, onPickCandidate }: Props) {
  const tts = useTts();
  const question = view.kind === "saved" ? view.turn.question : view.question;
  const speech = view.kind === "answer" ? speechOf(view.answer) : view.kind === "saved" ? view.turn.answer : "";

  return (
    <section className="advisor-card" aria-label="Gemini answer" aria-live="polite">
      <header className="advisor-head">
        <span className="eyebrow">Gemini advisor</span>
        <button
          type="button"
          className="icon-btn"
          aria-label="Close"
          onClick={() => {
            tts.stop();
            onClose();
          }}
        >
          ✕
        </button>
      </header>
      <p className="advisor-question">{question}</p>

      {view.kind === "loading" && (
        <p className="muted small">
          <span className="spinner" /> Analyzing…
        </p>
      )}
      {view.kind === "error" && <p className="panel-error">{view.error}</p>}

      {view.kind === "answer" && <AnswerBody answer={view.answer} profileSector={profileSector} onPick={onPickCandidate} />}

      {view.kind === "saved" && (
        <>
          <p className="muted small">
            Saved · {new Date(view.turn.at).toLocaleString("en-GB")} · {view.turn.sector}
          </p>
          {view.turn.verdict && view.turn.roi != null && (
            <Summary verdict={view.turn.verdict} roi={view.turn.roi} payback={paybackOf(view.turn.roi)} footfall={view.turn.footfall} />
          )}
          <p className="advisor-text">{view.turn.answer}</p>
        </>
      )}

      {speech && (
        <div className="report-actions">
          <button type="button" className="ghost-btn" disabled={tts.state === "loading"} onClick={() => void tts.toggle(speech)}>
            {tts.state === "loading" ? "Preparing voice…" : tts.state === "playing" ? "■ Stop" : "▶ Listen"}
          </button>
        </div>
      )}
      {tts.error && <p className="panel-error">Audio: {tts.error}</p>}
    </section>
  );
}

/** Same rule as the backend: months to recover the investment, if within 20 years. */
function paybackOf(roi: number): number | null {
  const m = Math.round(1200 / roi);
  return roi > 0 && m <= 240 ? m : null;
}

function AnswerBody({ answer: a, profileSector, onPick }: { answer: Answer; profileSector: string; onPick: (c: Candidate) => void }) {
  return (
    <>
      {a.search && (
        <p className="muted small advisor-search">
          Searched <strong>{a.search.sector}</strong> in {a.search.town ?? "the area around the selected point"} ·{" "}
          {a.search.cellsScored} areas scored
          {a.search.cellsPending > 0 && ` · ${a.search.cellsPending} still loading`}
        </p>
      )}
      {a.answer && (a.question || a.needsLocation || !a.verdict) && (
        <p className={`advisor-answer ${a.inScope ? "" : "is-off"}`}>{a.answer}</p>
      )}
      {!a.inScope && (
        <p className="muted small">
          Outside what the advisor answers: ask about this location, its market, competition, flood risk or profitability.
        </p>
      )}
      {a.inScope && a.verdict && a.roi != null && (
        <>
          {a.search && <p className="advisor-subhead">Option 1</p>}
          <Summary verdict={a.verdict} roi={a.roi} payback={a.paybackMonths} footfall={a.footfall} />
          {a.nearestCompetitor && <p className="muted small">Nearest competitor: {a.nearestCompetitor}</p>}
          <p className="advisor-text">{a.explanation}</p>
          {a.candidates.length > 0 && <Candidates answer={a} onPick={onPick} profileSector={profileSector} />}
          {!a.ai && <p className="muted small">Gemini unavailable: base model only ({a.aiError}).</p>}
        </>
      )}
    </>
  );
}
