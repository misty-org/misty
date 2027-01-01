import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  QuitDialog,
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@misty-ui/desktop";
import { hasTauriInternals } from "@shared/platform/tauri";
import { hasUnsyncedWork, requestUnsavedCloseDialog } from "@features/account/sync";
import { readQuitMode } from "./quitMode";
import { flushWorkspaceRecovery } from "./recoveryStorage";

interface HeldQuit {
  unsaved: number;
  workspaceFiles?: number;
  closing: boolean;
  explicitQuit?: boolean;
  runs?: number;
  terminals?: number;
  unsure?: boolean;
}
function activity({ runs: agents = 0, terminals = 0, unsure }: HeldQuit) {
  if (unsure) return "Misty couldn’t check which agents are running.";
  return [
    agents === 1 ? "1 agent is working." : agents > 1 ? `${agents} agents are working.` : "",
    terminals === 1
      ? "1 terminal is open."
      : terminals > 1
        ? `${terminals} terminals are open.`
        : "",
  ]
    .filter(Boolean)
    .join(" ");
}

export function UnsavedQuitGuard() {
  const [held, setHeld] = useState<HeldQuit | null>(null);
  const [unsaved, setUnsaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function finish(request: HeldQuit, action: "hide" | "stop" | "close", discard = false) {
    setBusy(true);
    setError("");
    try {
      if (!discard && action !== "hide" && request.unsaved > 0) {
        try {
          await flushWorkspaceRecovery();
        } catch {
          setHeld(request);
          setUnsaved(true);
          return;
        }
      }
      if (!discard && action !== "hide" && request.workspaceFiles) {
        setHeld(request);
        setUnsaved(true);
        return;
      }
      await invoke("app_quit_confirmed", {
        ...(action === "close" ? { closing: true } : { closing: false, runs: action }),
        ...(discard && request.workspaceFiles ? { discardWorkspaceFiles: true } : {}),
      });
      setHeld(null);
    } catch (cause) {
      setHeld(request);
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    if (!hasTauriInternals()) return;
    const stop = listen<HeldQuit>("misty://unsaved-before-quit", async ({ payload }) => {
      if (hasUnsyncedWork() && requestUnsavedCloseDialog(payload.closing)) {
        return;
      }
      setError("");
      setUnsaved(false);
      if (payload.closing) {
        await finish(payload, "close");
        return;
      }
      const mode = readQuitMode();
      const activeWork =
        (payload.runs ?? 0) > 0 || (payload.terminals ?? 0) > 0 || Boolean(payload.unsure);
      if (mode === "none") {
        // Only ignore window-close quit requests; always allow explicit app quit (Cmd+Q / tray Quit) to proceed.
        if (!payload.explicitQuit) return;
        if (activeWork) {
          setHeld(payload);
        } else {
          await finish(payload, "stop");
        }
        return;
      }
      if (mode === "background") {
        await finish(payload, "hide");
        return;
      }
      if (mode === "linked") {
        await finish(payload, "stop");
        return;
      }
      if (mode === "stop_if_idle") {
        await finish(payload, activeWork ? "hide" : "stop");
        return;
      }
      setHeld(payload);
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);
  if (!held) return null;
  if (!unsaved && !held.closing)
    return (
      <QuitDialog
        activity={activity(held)}
        error={error}
        busy={busy}
        onCancel={() => setHeld(null)}
        onHide={() => void finish(held, "hide")}
        onStop={() => void finish(held, "stop")}
      />
    );
  if (!unsaved && !error) return null;
  const changes = `${held.unsaved} change${held.unsaved === 1 ? "" : "s"}`;
  const fileWarning = held.workspaceFiles
    ? held.workspaceFiles === 1
      ? "A workspace window has unsaved file edits. Continuing discards those edits."
      : held.workspaceFiles +
        " workspace windows have unsaved file edits. Continuing discards those edits."
    : "";
  return (
    <AlertDialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) setHeld(null);
      }}
    >
      <AlertDialogContent className="max-w-sm">
        <AlertDialogHeader>
          <AlertDialogTitle>
            {unsaved ? "Some changes are not saved on this device" : "Couldn’t close the window"}
          </AlertDialogTitle>
          <AlertDialogDescription>
            {error ||
              [fileWarning, held.unsaved ? `${changes} exist only in this window.` : ""]
                .filter(Boolean)
                .join(" ")}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={busy}>Keep Misty open</AlertDialogCancel>
          {unsaved && (
            <AlertDialogAction
              disabled={busy}
              onClick={(event) => {
                event.preventDefault();
                void finish(held, held.closing ? "close" : "stop", true);
              }}
            >
              {held.closing ? "Close anyway" : "Quit anyway"}
            </AlertDialogAction>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
