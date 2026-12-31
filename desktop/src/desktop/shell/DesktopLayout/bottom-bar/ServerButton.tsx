import { Server } from "lucide-react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  IconButton,
  IndicatorDot,
  ToolSuspense,
  lazyTool,
} from "@misty-ui/desktop";
import { useSpacesConnection } from "@/features/spaces";
import { useSyncStatusStore, useSyncSummary, type SyncItemState } from "@/features/sync";
import { useServerDialog } from "@/shared/lib/serverDialog";

const HubServer = lazyTool(() =>
  import("@/desktop/shell/DesktopLayout/hub/HubServer").then((m) => ({
    default: m.HubServer,
  })),
);

/** Opens Server status, sync status, connection, and self-hosting setup from the bottom bar. */
export function ServerButton() {
  const open = useServerDialog((state) => state.open);
  const openDialog = useServerDialog((state) => state.openDialog);
  const close = useServerDialog((state) => state.close);
  const connection = useSpacesConnection((state) => state.state);
  const summary = useSyncSummary();
  const networkOnline = useSyncStatusStore((state) => state.networkOnline);

  const effectiveSync: SyncItemState =
    !networkOnline && summary.unsyncedCount > 0 && summary.state !== "error"
      ? "offline_waiting"
      : summary.state;

  let dot: "failed" | "waiting" | "working" | undefined;
  let label = "Server";

  if (effectiveSync === "error") {
    dot = "failed";
    label =
      summary.errorCount === 1
        ? "Server, 1 sync error"
        : `Server, ${summary.errorCount} sync errors`;
  } else if (effectiveSync === "offline_waiting" || !networkOnline) {
    dot = "waiting";
    label =
      summary.pendingCount > 0
        ? `Server, offline (${summary.pendingCount} waiting)`
        : "Server, offline";
  } else if (connection === "reconnecting") {
    dot = "waiting";
    label = "Server, reconnecting";
  } else if (effectiveSync === "syncing") {
    dot = "working";
    label =
      summary.pendingCount > 0 ? `Server, syncing ${summary.pendingCount}` : "Server, syncing";
  } else if (connection === "connecting") {
    dot = "working";
    label = "Server, connecting";
  } else if (summary.totalItems > 0) {
    label = "Server, synced";
  } else if (connection === "connected") {
    label = "Server, connected";
  }

  return (
    <>
      <span className="relative flex">
        <IconButton
          label={label}
          aria-pressed={open}
          onClick={() => (open ? close() : openDialog())}
        >
          <Server />
        </IconButton>
        {/* The bar's ends clip whatever hangs over them, so the dot stays inside the button. */}
        {dot ? <IndicatorDot state={dot} className="top-0.5 right-0.5" /> : null}
      </span>
      <Dialog open={open} onOpenChange={(next) => (!next ? close() : openDialog())}>
        <DialogContent size="lg" layout="scroll">
          <DialogHeader>
            <DialogTitle>Server</DialogTitle>
          </DialogHeader>
          <DialogBody>
            {open ? (
              <ToolSuspense label="Loading server" what="server settings">
                <HubServer inDialog />
              </ToolSuspense>
            ) : null}
          </DialogBody>
        </DialogContent>
      </Dialog>
    </>
  );
}
