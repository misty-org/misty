import { sessionDestination } from "./workbench/workspaces/open_workspace_session";
import { useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ResourceManager, notify } from "@misty/ui";
import { controlResourceSession, readResourceSessions } from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { readHostResources } from "@/native/host_resources";
import { formatBytes } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { AgentDashboardContext, useBottomBarOpen } from "./bottom_bar_open_context";
import { globalScopeKey, useNavigationOwner } from "./shell_modes";
import { workspacePath } from "./workbench/workspaces/catalog";
import { WorkspaceStorage } from "./WorkspaceStorage";
import { revealDestination } from "./use_shell_navigation";

function useSample<T>(read: () => Promise<T>, interval: number, paused = false) {
  const [value, setValue] = useState<T>();
  const [busy, setBusy] = useState(true);
  const [revision, setRevision] = useState(0);
  const refresh = () => setRevision((n) => n + 1);
  useEffect(() => {
    if (paused) return;
    let cancelled = false;
    let pending = false;
    const update = async () => {
      if (pending || document.hidden) return;
      pending = true;
      setBusy(true);
      try {
        const next = await read();
        if (!cancelled) setValue(next);
      } catch {
        if (!cancelled) setValue(undefined);
      } finally {
        pending = false;
        if (!cancelled) setBusy(false);
      }
    };
    void update();
    const timer = interval ? window.setInterval(update, interval) : undefined;
    if (interval) document.addEventListener("visibilitychange", update);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, [read, interval, revision, paused]);
  return { value, busy, refresh };
}

export function ResourceStatus() {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  if (!hasTauriInternals() || !account || (id && space?.id !== id)) return null;
  const scope = globalScopeKey(account, profile, windowId);
  return <Resources key={scope} scope={scope} spaceId={id} />;
}

function Resources({ scope, spaceId }: { scope: string; spaceId: string | null }) {
  const dashboard = useContext(AgentDashboardContext);
  const openView = useBottomBarOpen();
  const [open, setOpen] = useState(false);
  const active = useRef(false);
  useLayoutEffect(() => {
    active.current = open;
    return () => {
      active.current = false;
    };
  }, [open]);
  const host = useSample(readHostResources, open ? 3000 : 15000);
  const read = useCallback(() => readResourceSessions(scope), [scope]);
  // The open dashboard owns the scoped inventory until it closes.
  const terminals = useSample(read, open ? 3000 : 30000, dashboard?.open);
  useLayoutEffect(() => {
    if (dashboard?.open) setOpen(false);
  }, [dashboard?.open]);
  const value = host.value;
  return (
    <ResourceManager
      open={open}
      onDashboard={dashboard?.show}
      onOpenChange={setOpen}
      host={
        value && {
          cpuCount: value.cpuCount,
          cpuPercent: value.cpuPercent,
          memoryShare: value.memoryTotal > 0 ? value.memoryUsed / value.memoryTotal : 0,
          memoryLabel: `${formatBytes(value.memoryUsed)} of ${formatBytes(value.memoryTotal)}`,
        }
      }
      storage={
        open ? (
          <WorkspaceStorage
            scope={scope}
            onOpen={(id) => {
              if (!active.current) return;
              setOpen(false);
              revealDestination(workspacePath(spaceId, id), openView);
            }}
          />
        ) : undefined
      }
      sessions={terminals.value}
      busy={host.busy}
      readingSessions={terminals.busy}
      onRefresh={() => {
        host.refresh();
        terminals.refresh();
      }}
      onReveal={async (session) => {
        await controlResourceSession(scope, session, "reveal", () => active.current);
        if (!active.current) return;
        setOpen(false);
        const route = sessionDestination(scope, session);
        if (route) revealDestination(route, openView);
        else
          notify({
            message:
              "This session has no active workspace. Open a terminal in an agent’s side panel.",
          });
      }}
      onEnd={(session) => controlResourceSession(scope, session, "end", () => active.current)}
    />
  );
}
