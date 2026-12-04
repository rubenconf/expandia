import { useCallback, useEffect, useRef, useState } from "react";

import { post, useApi } from "../api";

/** Reads a text aloud with ElevenLabs through the backend. Must start from a click (autoplay). */
export function useTts() {
  const api = useApi();
  const [state, setState] = useState<"idle" | "loading" | "playing">("idle");
  const [error, setError] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);

  const stop = useCallback(() => {
    const audio = audioRef.current;
    audioRef.current = null;
    if (audio) {
      audio.pause();
      URL.revokeObjectURL(audio.src);
    }
    setState("idle");
  }, []);
  useEffect(() => stop, [stop]);

  const toggle = useCallback(
    async (text: string) => {
      if (state !== "idle") return stop();
      setError(null);
      setState("loading");
      try {
        const blob = await api<Blob>("/api/tts", post({ text }));
        const audio = new Audio(URL.createObjectURL(blob));
        audioRef.current = audio;
        audio.onended = stop;
        await audio.play();
        setState("playing");
      } catch (e) {
        stop();
        setError((e as Error).message);
      }
    },
    [api, state, stop],
  );

  return { state, error, toggle, stop };
}
