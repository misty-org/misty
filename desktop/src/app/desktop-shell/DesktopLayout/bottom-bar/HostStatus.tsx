import { sessionDestination } from "@features/build/workspaces/openWorkspaceSession";
import {
  lazy,
  Suspense,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { ResourceManager, notify } from "@misty-ui/desktop";
import { controlResourceSession, readResourceSessions } from "@features/agents";
import { useSpaceWindowStore } from "@app/windows";
import { useWindowSpace } from "@features/spaces";
import { readHostResources } from "@api/native/hostResources";
import { formatBytes } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";
import { AgentDashboardContext, useBottomBarOpen } from "@app/shell/bottomBarOpenContext";
import { globalScopeKey, useNavigationOwner } from "@app/shell/shellModes";
import { workspaceThreadPath } from "@features/build/workspaces/workspaceThread";
import { revealDestination } from "@app/shell/pageDestinations";

const WorkspaceStorage = lazy(() =>
  import("@features/settings/shell/WorkspaceStorage").then((module) => ({
    default: module.WorkspaceStorage,
  })),
);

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
  return <Resources key={scope} scope={scope} />;
}

function Resources({ scope }: { scope: string }) {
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
          <Suspense fallback={null}>
            <WorkspaceStorage
              scope={scope}
              onOpen={(id) => {
                if (!active.current) return;
                setOpen(false);
                revealDestination(workspaceThreadPath(scope, id) ?? "/build", openView);
              }}
            />
          </Suspense>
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
            message: "This session has no open thread. Open a terminal in an agent’s side panel.",
          });
      }}
      onEnd={(session) => controlResourceSession(scope, session, "end", () => active.current)}
    />
  );
}
