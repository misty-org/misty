import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { hasTauriInternals } from "@/shared/platform/tauri";

export interface BrowserLogRow {
  seq: number;
  at: number;
  callId: string;
  scopeId: string;
  operation: string;
  target: string;
  url: string;
  title: string;
  verdict: "" | "navigated" | "changed" | "unchanged";
  state: "completed" | "failed";
  error: string;
  note: string;
  durationMs: number;
  nested: boolean;
  picture: string;
}

const call = <T>(command: string, args: Record<string, unknown>, fallback: T): Promise<T> =>
  hasTauriInternals() ? invoke<T>(command, args) : Promise.resolve(fallback);

export const browserLogAPI = {
  rows: (runId: string) => call<BrowserLogRow[]>("agent_browser_log", { runId }, []),
  picture: (runId: string, picture: string) =>
    call<string>("agent_browser_log_picture", { runId, picture }, ""),
  /** Calls back each time an agent did something on one of its pages. */
  watch: (logged: () => void): (() => void) => {
    if (!hasTauriInternals()) return () => undefined;
    const listener = getCurrentWebview().listen("misty://agent-browser-log", logged);
    return () => void listener.then((stop) => stop());
  },
};
