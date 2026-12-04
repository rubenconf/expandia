import { useRef, useState } from "react";

import type { Turn } from "../api";
import { useSpeechInput } from "../hooks/useSpeechInput";

type Props = {
  loading: boolean;
  hasPoint: boolean;
  /** The zone panel is open: shift left so they do not overlap. */
  shifted: boolean;
  /** Oldest first, as the backend returns it. */
  history: Turn[];
  onSubmit: (message: string) => void;
  onPickHistory: (turn: Turn) => void;
  /** Deletes one question, or all with null; resolves to how many were removed. */
  onDelete: (at: number | null) => Promise<number>;
};

function dayLabel(at: number): string {
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  return new Date(at).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
}

const time = (at: number) => new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

function MicIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <rect x="9" y="2" width="6" height="12" rx="3" />
      <path d="M5 10v1a7 7 0 0 0 14 0v-1" />
      <path d="M12 18v4" />
    </svg>
  );
}

function History({ history, onPick, onDelete }: { history: Turn[]; onPick: (t: Turn) => void; onDelete: Props["onDelete"] }) {
  const [filter, setFilter] = useState("");
  const [confirmAll, setConfirmAll] = useState(false);
  const [deleting, setDeleting] = useState<number | "all" | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const all = [...history].reverse();
  const f = filter.trim().toLowerCase();
  const shown = (f ? all.filter((t) => `${t.question} ${t.sector} ${t.answer}`.toLowerCase().includes(f)) : all).slice(0, 60);

  const remove = async (at: number | null) => {
    setDeleting(at ?? "all");
    setNotice(null);
    try {
      const n = await onDelete(at);
      setNotice(`Deleted ${n} ${n === 1 ? "entry" : "entries"}`);
    } catch (e) {
      setNotice(`Could not delete: ${(e as Error).message}`);
    } finally {
      setDeleting(null);
      setConfirmAll(false);
    }
  };

  return (
    <div className="chat-history" aria-label="Previous questions">
      <div className="chat-history-head">
        <strong>Previous questions</strong>
        <span className="muted small">{all.length} saved to your account</span>
        {all.length > 0 &&
          (confirmAll ? (
            <span className="chq-confirm">
              <button type="button" className="chq-danger" disabled={deleting != null} onClick={() => void remove(null)}>
                {deleting === "all" ? "Deleting…" : "Delete all?"}
              </button>
              <button type="button" className="chq-link" onClick={() => setConfirmAll(false)}>
                Cancel
              </button>
            </span>
          ) : (
            <button type="button" className="chq-link" onClick={() => setConfirmAll(true)}>
              Delete all
            </button>
          ))}
      </div>
      {notice && <p className="chq-notice small">{notice}</p>}
      {all.length > 4 && (
        <input
          className="chat-history-filter"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Search previous questions…"
          aria-label="Search previous questions"
        />
      )}
      {all.length === 0 && <p className="muted small">No questions yet. Ask something below.</p>}
      {all.length > 0 && shown.length === 0 && <p className="muted small">No matches.</p>}
      <ul>
        {shown.map((t, i) => (
          <li key={t.at}>
            {(i === 0 || dayLabel(shown[i - 1].at) !== dayLabel(t.at)) && <div className="chat-history-day">{dayLabel(t.at)}</div>}
            <div className="chq-row">
              <button type="button" className="chat-history-item" onClick={() => onPick(t)}>
                <span className="chq-title">{t.question}</span>
                <span className="chq-meta">
                  {t.verdict && <span className={`verdict-dot v-${t.verdict}`} aria-hidden="true" />}
                  {t.roi != null && (
                    <span className={t.roi < 0 ? "roi-neg" : "roi-pos"}>
                      ROI {t.roi > 0 ? "+" : ""}
                      {t.roi}%
                    </span>
                  )}
                  <span className="muted">{t.sector}</span>
                  <span className="muted">{time(t.at)}</span>
                </span>
              </button>
              <button
                type="button"
                className="chq-delete"
                aria-label={`Delete "${t.question}"`}
                disabled={deleting != null}
                onClick={() => void remove(t.at)}
              >
                {deleting === t.at ? "…" : "✕"}
              </button>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Floating chat bar at the bottom: text or dictation, and the saved questions. */
export default function ChatBar({ loading, hasPoint, shifted, history, onSubmit, onPickHistory, onDelete }: Props) {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const mic = useSpeechInput((t) => {
    setText((prev) => (prev.trim() ? `${prev.trim()} ${t}` : t));
    requestAnimationFrame(() => inputRef.current?.focus());
  });
  const recording = mic.state === "recording";
  const transcribing = mic.state === "transcribing";

  const placeholder = recording
    ? `Listening… ${Math.floor(mic.seconds / 60)}:${String(mic.seconds % 60).padStart(2, "0")} · tap ■ to stop`
    : transcribing
      ? "Transcribing…"
      : loading
        ? "Gemini is thinking…"
        : hasPoint
          ? "Ask about this location or press ↑ for the report"
          : "Select a point, or ask about a town (e.g. a gym in Girona)";

  return (
    <div className={`chat-bar-wrap ${shifted ? "shifted" : ""}`}>
      {open && (
        <History
          history={history}
          onDelete={onDelete}
          onPick={(t) => {
            onPickHistory(t);
            setOpen(false);
          }}
        />
      )}
      {mic.error && (
        <div className="chat-toast" role="status">
          {mic.error}
          <button type="button" aria-label="Dismiss" onClick={mic.clearError}>
            ✕
          </button>
        </div>
      )}
      <form
        className="chat-bar"
        onSubmit={(e) => {
          e.preventDefault();
          if (loading || mic.state !== "idle") return;
          onSubmit(text.trim());
          setText("");
          setOpen(false);
        }}
      >
        <button
          type="button"
          className={`chat-icon ${open ? "on" : ""}`}
          aria-label="Previous questions"
          title="Previous questions"
          onClick={() => setOpen((o) => !o)}
        >
          ⟲
        </button>
        <input
          ref={inputRef}
          value={text}
          onChange={(e) => setText(e.target.value)}
          disabled={transcribing}
          placeholder={placeholder}
          aria-label="Ask Gemini"
        />
        {mic.supported && (
          <button
            type="button"
            className={`chat-icon chat-mic ${recording ? "recording" : ""}`}
            aria-label={recording ? "Stop recording" : "Dictate your question"}
            disabled={transcribing || loading}
            onClick={() => {
              mic.clearError();
              if (recording) mic.stop();
              else void mic.start();
            }}
          >
            {transcribing ? <span className="spinner" /> : recording ? <span className="mic-stop" aria-hidden="true" /> : <MicIcon />}
          </button>
        )}
        <button type="submit" className="chat-send" disabled={loading || mic.state !== "idle"} aria-label="Send">
          {loading ? <span className="spinner" /> : "↑"}
        </button>
      </form>
    </div>
  );
}
