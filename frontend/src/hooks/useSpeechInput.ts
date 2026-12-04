import { useCallback, useEffect, useRef, useState } from "react";

import { useApi } from "../api";

type SttState = "idle" | "recording" | "transcribing";

/** Longest clip: recording stops on its own after this. */
const MAX_RECORD_MS = 60_000;

/** First container the browser can record (Chrome/Firefox: webm/ogg Opus, Safari: mp4). */
function pickMime(): string | undefined {
  const options = ["audio/webm;codecs=opus", "audio/webm", "audio/ogg;codecs=opus", "audio/mp4"];
  return options.find((m) => typeof MediaRecorder !== "undefined" && MediaRecorder.isTypeSupported(m));
}

/**
 * Microphone → text for the chat bar. Records with MediaRecorder and sends the clip to the
 * authenticated `/api/stt` endpoint (ElevenLabs Scribe): no key in the browser.
 */
export function useSpeechInput(onText: (text: string) => void) {
  const api = useApi();
  const [state, setState] = useState<SttState>("idle");
  const [error, setError] = useState<string | null>(null);
  const [seconds, setSeconds] = useState(0);
  const recRef = useRef<MediaRecorder | null>(null);
  const timersRef = useRef<number[]>([]);
  const onTextRef = useRef(onText);
  onTextRef.current = onText;

  const supported =
    typeof window !== "undefined" &&
    typeof MediaRecorder !== "undefined" &&
    !!navigator.mediaDevices?.getUserMedia;

  const clearTimers = () => {
    timersRef.current.forEach((t) => window.clearInterval(t));
    timersRef.current = [];
  };

  const transcribe = useCallback(
    async (blob: Blob) => {
      setState("transcribing");
      try {
        const body = await api<{ text: string }>("/api/stt", {
          method: "POST",
          headers: { "Content-Type": blob.type || "audio/webm" },
          body: blob,
        });
        const text = String(body.text ?? "").trim();
        if (!text) setError("I didn't catch that. Try again a bit closer to the microphone.");
        else onTextRef.current(text);
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setState("idle");
      }
    },
    [api],
  );

  const start = useCallback(async () => {
    if (!supported || state !== "idle") return;
    setError(null);
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      setError("Microphone access was blocked. Allow it in the browser to dictate.");
      return;
    }
    const mime = pickMime();
    const rec = new MediaRecorder(stream, mime ? { mimeType: mime } : undefined);
    const chunks: Blob[] = [];
    rec.ondataavailable = (e) => e.data.size && chunks.push(e.data);
    rec.onstop = () => {
      clearTimers();
      stream.getTracks().forEach((t) => t.stop());
      recRef.current = null;
      const blob = new Blob(chunks, { type: (rec.mimeType || mime || "audio/webm").split(";")[0] });
      if (blob.size < 1000) {
        setState("idle");
        setError("The recording was too short.");
        return;
      }
      void transcribe(blob);
    };
    recRef.current = rec;
    rec.start();
    setSeconds(0);
    setState("recording");
    const started = Date.now();
    timersRef.current.push(
      window.setInterval(() => {
        const s = Math.floor((Date.now() - started) / 1000);
        setSeconds(s);
        if (Date.now() - started >= MAX_RECORD_MS && rec.state === "recording") rec.stop();
      }, 250),
    );
  }, [supported, state, transcribe]);

  const stop = useCallback(() => {
    if (recRef.current?.state === "recording") recRef.current.stop();
  }, []);

  // Release the microphone if the component goes away mid-recording.
  useEffect(
    () => () => {
      clearTimers();
      const rec = recRef.current;
      if (rec && rec.state === "recording") {
        rec.onstop = null;
        rec.stop();
        rec.stream.getTracks().forEach((t) => t.stop());
      }
    },
    [],
  );

  return { state, error, seconds, supported, start, stop, clearError: () => setError(null) };
}
