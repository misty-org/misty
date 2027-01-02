import { useEffect } from "react";
import { watchBrowserKeyboard } from "@app/windows";
import { hasTauriInternals } from "@shared/platform/tauri";
import { listenBrowserInteractionEvents } from "./browserInteractionListeners";
import { listenBrowserPageEvents } from "./browserPageListeners";

export function useBrowserNativeEvents(): void {
  useEffect(() => {
    if (!hasTauriInternals()) return;
    let disposed = false;
    const isDisposed = () => disposed;
    const stopKeyboard = watchBrowserKeyboard();
    const listeners = Promise.all([
      ...listenBrowserPageEvents({ isDisposed }),
      ...listenBrowserInteractionEvents({ isDisposed }),
    ]);
    return () => {
      disposed = true;
      stopKeyboard();
      void listeners.then((unlisten) => unlisten.forEach((stop) => stop()));
    };
  }, []);
}
