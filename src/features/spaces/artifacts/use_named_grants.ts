import { APIRequestError } from "@/api/client";
import { useCallback, useLayoutEffect, useState } from "react";
import {
  apiSessionInvalidEvent,
  isAPISignedOut,
  isAPISessionTransitioning,
  readAPISessionGeneration,
} from "@/api/client/session";
import { onRealtimeConnection, onRealtimeMessage } from "@/api/realtime/realtime_extras";
import { libraryAPI, type NamedGrant } from "./personal_library";

const accountEvents = [
  "misty:account-scope-will-reset",
  "misty:account-scope-reset",
  apiSessionInvalidEvent,
];

export function useLibraryAccount() {
  const [generation] = useState(readAPISessionGeneration);
  const [ended, setEnded] = useState(false);
  useLayoutEffect(() => {
    const reset = () => setEnded(true);
    for (const event of accountEvents) window.addEventListener(event, reset);
    return () => {
      for (const event of accountEvents) window.removeEventListener(event, reset);
    };
  }, []);
  return (
    !ended &&
    generation === readAPISessionGeneration() &&
    !isAPISignedOut() &&
    !isAPISessionTransitioning()
  );
}

type Snapshot = { rows: NamedGrant[]; signal: AbortSignal };

export function useNamedGrants(source: "received" | { id: string } | undefined) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [disabled, setDisabled] = useState(false);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const id = source === "received" ? "" : source?.id || undefined;
  const reload = useCallback(() => setAttempt((n) => n + 1), []);
  useLayoutEffect(() => {
    setSnapshot(undefined);
    setFailed(false);
    setDisabled(false);
    if (id === undefined) return;
    const generation = readAPISessionGeneration();
    let pending: AbortController | undefined;
    let started = 0;
    let access: AbortController | undefined;
    let previous: NamedGrant[] | undefined;
    let ended = false;
    const clear = () => {
      pending?.abort();
      pending = undefined;
      access?.abort();
      previous = undefined;
      setSnapshot(undefined);
    };
    const offline = () => {
      clear();
      setFailed(true);
    };
    const reset = () => {
      ended = true;
      clear();
    };
    const current = () =>
      generation === readAPISessionGeneration() &&
      !isAPISignedOut() &&
      !isAPISessionTransitioning();
    const load = async () => {
      if (ended || pending || document.visibilityState === "hidden") return;
      if (!current()) return reset();
      if (navigator.onLine === false) return offline();
      const request = new AbortController();
      pending = request;
      started = Date.now();
      try {
        const rows = id
          ? await libraryAPI.grants(id, request.signal)
          : await libraryAPI.shared(request.signal);
        if (request.signal.aborted) return;
        if (!current()) return reset();
        if (!Array.isArray(rows)) throw new Error("Missing grant list");
        setDisabled(false);
        setFailed(false);
        if (previous && JSON.stringify(previous) === JSON.stringify(rows)) return;
        access?.abort();
        access = new AbortController();
        previous = rows;
        setSnapshot({ rows, signal: access.signal });
      } catch (error) {
        if (request.signal.aborted) return;
        clear();
        setDisabled(!id && error instanceof APIRequestError && error.status === 404);
        setFailed(true);
      } finally {
        if (pending === request) pending = undefined;
      }
    };
    const refresh = () => {
      clear();
      void load();
    };
    const control = onRealtimeMessage("control", ({ action }) => {
      if (action === "library.changed" || action === "friends.changed") refresh();
    });
    const connection = onRealtimeConnection(refresh);
    const timer = window.setInterval(() => {
      if (pending && Date.now() - started >= 15000) clear();
      void load();
    }, 15000);
    for (const event of accountEvents) window.addEventListener(event, reset);
    window.addEventListener("focus", load);
    window.addEventListener("online", refresh);
    window.addEventListener("offline", offline);
    document.addEventListener("visibilitychange", refresh);
    void load();
    return () => {
      ended = true;
      pending?.abort();
      access?.abort();
      control();
      connection();
      window.clearInterval(timer);
      for (const event of accountEvents) window.removeEventListener(event, reset);
      window.removeEventListener("focus", load);
      window.removeEventListener("online", refresh);
      window.removeEventListener("offline", offline);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [id, attempt]);
  return { snapshot, failed, disabled, reload };
}
