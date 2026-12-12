import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { flushWorkspaceRecovery } from "./recovery_storage";
import { RunsQuitDialog } from "./RunsQuitDialog";

interface HeldQuit {
  unsaved: number;
  closing: boolean;
  runs?: number;
  turns?: number;
  terminals?: number;
  unsure?: boolean;
}
const finish = (closing: boolean, runs?: "keep" | "stop") =>
  invoke("app_quit_confirmed", runs ? { closing, runs } : { closing });
const going = (held: HeldQuit) =>
  !held.closing &&
  ((held.runs ?? 0) > 0 ||
    (held.turns ?? 0) > 0 ||
    (held.terminals ?? 0) > 0 ||
    Boolean(held.unsure));

export function UnsavedQuitGuard() {
  const [held, setHeld] = useState<HeldQuit | null>(null);
  const [asking, setAsking] = useState<HeldQuit | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const stop = listen<HeldQuit>("misty://unsaved-before-quit", async ({ payload }) => {
      try {
        if (payload.unsaved > 0) await flushWorkspaceRecovery();
      } catch {
        setHeld(payload);
        return;
      }
      if (going(payload)) setAsking(payload);
      else await finish(payload.closing);
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);
  if (asking)
    return (
      <RunsQuitDialog
        going={{
          runs: asking.runs ?? 0,
          turns: asking.turns ?? 0,
          terminals: asking.terminals ?? 0,
          unsure: asking.unsure ?? false,
        }}
        busy={busy}
        onCancel={() => setAsking(null)}
        onQuit={(runs) => {
          setBusy(true);
          void finish(false, runs).finally(() => setBusy(false));
        }}
      />
    );
  if (!held) return null;
  const changes = `${held.unsaved} change${held.unsaved === 1 ? "" : "s"}`;
  return (
    <AlertDialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) setHeld(null);
      }}
    >
      <AlertDialogContent className="max-w-sm">
        <AlertDialogHeader>
          <AlertDialogTitle>Some changes are not saved on this computer</AlertDialogTitle>
          <AlertDialogDescription>{changes} exist only in this window.</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={busy}>Keep Misty open</AlertDialogCancel>
          <AlertDialogAction
            disabled={busy}
            onClick={(event) => {
              event.preventDefault();
              if (going(held)) {
                setHeld(null);
                setAsking(held);
                return;
              }
              setBusy(true);
              void finish(held.closing).finally(() => setBusy(false));
            }}
          >
            {held.closing ? "Close anyway" : "Quit anyway"}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
