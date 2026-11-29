import { getCurrentWindow } from "@tauri-apps/api/window";
import { hasTauriInternals } from "./tauri";

const listeners = new Set<() => void>();
let stopNative: Promise<() => void> | null = null;

function notify() {
  for (const listener of [...listeners]) listener();
}

function start() {
  if (!hasTauriInternals()) {
    window.addEventListener("focus", notify);
    return;
  }
  stopNative = getCurrentWindow()
    .onFocusChanged(({ payload }) => {
      if (payload) notify();
    })
    .catch(() => {
      window.addEventListener("focus", notify);
      return () => undefined;
    });
}

function stop() {
  window.removeEventListener("focus", notify);
  const stopping = stopNative;
  stopNative = null;
  void stopping?.then((unlisten) => unlisten());
}

export function onWindowFocus(listener: () => void): () => void {
  if (!listeners.size) start();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (!listeners.size) stop();
  };
}
