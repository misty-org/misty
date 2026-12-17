// Orca browser-reload-action and use-browser-load-stall-status, adapted to
// owner-only preview events. MIT, Copyright (c) 2026 Lovecast Inc.
import { useLayoutEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { setBrowserRuntimeKeepLive } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import type { Preview } from "./preview_history";
import { rememberSession } from "./workspace_sessions";

async function followPreview(id: string, report: (loading: boolean) => void) {
  if (!hasTauriInternals()) return;
  try {
    return await getCurrentWebview().listen<{ id: string; loading: boolean }>(
      "misty://preview-load",
      ({ payload }) => {
        if (payload?.id === id && typeof payload.loading === "boolean") report(payload.loading);
      },
    );
  } catch {
    // Older workers can still open the preview with a plain Reload button.
    return;
  }
}

export function usePreviewPage(
  request: Preview,
  publish: (page: Preview) => void,
  active: boolean,
) {
  const [page, setPage] = useState("");
  const [error, setError] = useState(false);
  const [load, setLoad] = useState<symbol>();
  const revision = useRef(0);
  const live = useRef<Preview | undefined>(undefined);
  const visible = useRef(active);
  useLayoutEffect(() => {
    visible.current = active;
  }, [active]);
  useLayoutEffect(() => {
    let disposed = false;
    let opened = false;
    let stop: (() => void) | undefined;
    const { id, modeScope, terminalId, folder, origin } = request;
    live.current = request;
    setPage("");
    setError(false);
    setLoad(undefined);
    setBrowserRuntimeKeepLive(id, true);
    const release = () =>
      void invoke("browser_webview_close", { request: { id } }).catch(() => undefined);
    // The initial page can start before create resolves. Listen first, and
    // ignore every event after the owner or native preview changes.
    queueMicrotask(async () => {
      if (disposed) return;
      stop = await followPreview(id, (value) => {
        if (disposed) return;
        revision.current++;
        setLoad(value ? Symbol() : undefined);
      });
      if (disposed) return stop?.();
      try {
        await invoke("browser_webview_create", {
          request: {
            id,
            url: "about:misty-local-preview",
            parked: true,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            localPreview: { modeScope, terminalId, folder, origin },
          },
        });
        opened = true;
        if (disposed) release();
        else {
          if (request.restoreSession) rememberSession(request.restoreSession, terminalId);
          publish(request);
          setPage(id);
        }
      } catch {
        setBrowserRuntimeKeepLive(id, false);
        if (!disposed) setError(true);
      }
    });
    return () => {
      disposed = true;
      live.current = undefined;
      stop?.();
      setBrowserRuntimeKeepLive(id, false);
      if (opened) release();
    };
  }, [request, publish]);

  const travel = (command: string, url?: string, bypassCache = false) => {
    if (!visible.current || !page || error || page !== request.id || live.current !== request)
      return;
    const turn = ++revision.current;
    const current = () => live.current === request && revision.current === turn;
    void invoke(command, {
      request: { id: page, ...(url ? { url } : {}), ...(bypassCache ? { bypassCache: true } : {}) },
    }).then(
      () => {
        if (command === "browser_webview_stop" && current()) setLoad(undefined);
      },
      () => {
        if (current()) setError(true);
      },
    );
  };
  const hardReload = () => travel("browser_webview_reload", undefined, true);
  return { page, error, loading: Boolean(load), load, travel, hardReload };
}
