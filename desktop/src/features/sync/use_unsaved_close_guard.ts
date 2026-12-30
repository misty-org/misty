import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  hasUnsyncedWork,
  syncAllNow,
  useSyncStatusStore,
  useSyncSummary,
  type SyncItemRecord,
} from "./sync_status_store";

let syncCloseDialogActive = false;

type CloseRequestListener = (closingOnlyWindow: boolean) => void;
const closeRequestListeners = new Set<CloseRequestListener>();

/** True while `UnsavedCloseDialog` is intercepting a close/quit request. */
export function isSyncCloseGuardOpen(): boolean {
  return syncCloseDialogActive;
}

/**
 * Allows Misty's native quit listener (`UnsavedQuitGuard`) to hand off a close/quit request
 * to `UnsavedCloseDialog` when unsynced turns, drafts, or documents exist, preventing
 * stacked modal dialogs on Cmd+Q or last-window close.
 * Returns `true` if a mounted close guard accepted the handoff.
 */
export function requestUnsavedCloseDialog(closingOnlyWindow: boolean): boolean {
  if (closeRequestListeners.size === 0) return false;
  for (const listener of closeRequestListeners) listener(closingOnlyWindow);
  return true;
}

export interface UnsavedCloseGuardState {
  open: boolean;
  unsyncedItems: SyncItemRecord[];
  syncing: boolean;
  error: string;
  networkOnline: boolean;
  cancel: () => void;
  closeAnyway: () => Promise<void>;
  syncAndClose: () => Promise<void>;
}

/**
 * Guards Tauri window close requests when turns, drafts, or collaborative documents
 * still have unsynced changes. Reloads are confirmed by `requestRendererReload` alone;
 * a `beforeunload` guard here would add the browser engine's own dialog on top of it.
 * Closes immediately without friction when everything is synced, and delegates confirmed
 * quits cleanly to Misty's existing `app_quit_confirmed` lifecycle command.
 */
export function useUnsavedCloseGuard(): UnsavedCloseGuardState {
  const summary = useSyncSummary();
  const networkOnline = useSyncStatusStore((s) => s.networkOnline);
  const [open, setOpen] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [error, setError] = useState("");
  const bypassCloseRef = useRef(false);
  const closingOnlyWindowRef = useRef(true);

  useEffect(() => {
    syncCloseDialogActive = open;
    return () => {
      syncCloseDialogActive = false;
    };
  }, [open]);

  // Accept handoffs from `UnsavedQuitGuard` (e.g. Cmd+Q or last-window close).
  useEffect(() => {
    const listener: CloseRequestListener = (closingOnlyWindow) => {
      if (bypassCloseRef.current || !hasUnsyncedWork()) return;
      closingOnlyWindowRef.current = closingOnlyWindow;
      setError("");
      setOpen(true);
    };
    closeRequestListeners.add(listener);
    return () => {
      closeRequestListeners.delete(listener);
    };
  }, []);

  // If background sync finishes every pending item while the dialog is idle, dismiss automatically.
  useEffect(() => {
    if (open && !syncing && summary.unsyncedItems.length === 0) {
      setOpen(false);
      setError("");
    }
  }, [open, summary.unsyncedItems.length, syncing]);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    let unlisten: (() => void) | undefined;

    void getCurrentWindow()
      .onCloseRequested((event) => {
        if (bypassCloseRef.current) return;
        if (!hasUnsyncedWork()) return;
        event.preventDefault();
        closingOnlyWindowRef.current = true;
        setError("");
        setOpen(true);
      })
      .then((stop) => {
        if (!active) stop();
        else unlisten = stop;
      })
      .catch(() => undefined);

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const performConfirmedClose = useCallback(async () => {
    bypassCloseRef.current = true;
    setOpen(false);
    setError("");

    if (!hasTauriInternals()) {
      window.close();
      return;
    }

    const closingOnly = closingOnlyWindowRef.current;
    if (!closingOnly) {
      try {
        await invoke("app_quit_confirmed", {
          closing: false,
          runs: "stop",
          discardWorkspaceFiles: true,
        });
        return;
      } catch (quitError) {
        bypassCloseRef.current = false;
        setError(quitError instanceof Error ? quitError.message : String(quitError));
        setOpen(true);
        return;
      }
    }

    try {
      await invoke("app_quit_confirmed", { closing: true });
      return;
    } catch (firstError) {
      const detail = firstError instanceof Error ? firstError.message : String(firstError);
      if (/last window/i.test(detail)) {
        try {
          await invoke("app_quit_confirmed", {
            closing: false,
            runs: "stop",
            discardWorkspaceFiles: true,
          });
          return;
        } catch (secondError) {
          bypassCloseRef.current = false;
          setError(secondError instanceof Error ? secondError.message : String(secondError));
          setOpen(true);
          return;
        }
      }
      if (/unsaved workspace files/i.test(detail)) {
        try {
          await invoke("app_quit_confirmed", {
            closing: true,
            discardWorkspaceFiles: true,
          });
          return;
        } catch {
          // Fall through to app stop quit.
        }
      }
      try {
        await invoke("app_quit_confirmed", {
          closing: false,
          runs: "stop",
          discardWorkspaceFiles: true,
        });
        return;
      } catch (fallbackError) {
        try {
          await getCurrentWindow().destroy();
        } catch {
          bypassCloseRef.current = false;
          setError(fallbackError instanceof Error ? fallbackError.message : String(fallbackError));
          setOpen(true);
        }
      }
    }
  }, []);

  const cancel = useCallback(() => {
    if (syncing) return;
    setOpen(false);
    setError("");
  }, [syncing]);

  const closeAnyway = useCallback(async () => {
    if (syncing) return;
    await performConfirmedClose();
  }, [performConfirmedClose, syncing]);

  const syncAndClose = useCallback(async () => {
    if (syncing) return;
    setSyncing(true);
    setError("");
    try {
      const result = await syncAllNow();
      if (!result.ok || hasUnsyncedWork()) {
        setError(
          result.error ||
            (!useSyncStatusStore.getState().networkOnline
              ? "This computer is offline. Reconnect to sync, or choose Close anyway."
              : "Some changes could not finish syncing yet."),
        );
        return;
      }
      await performConfirmedClose();
    } finally {
      setSyncing(false);
    }
  }, [performConfirmedClose, syncing]);

  return {
    open,
    unsyncedItems: summary.unsyncedItems,
    syncing,
    error,
    networkOnline,
    cancel,
    closeAnyway,
    syncAndClose,
  };
}
