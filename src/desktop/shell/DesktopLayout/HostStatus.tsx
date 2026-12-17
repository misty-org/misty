import { useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Copy, ExternalLink, Plug, RefreshCw } from "lucide-react";
import {
  Button,
  IconButton,
  ResourceManager,
  PaneLoading,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverText,
  PopoverTrigger,
  Text,
  notify,
} from "@misty/ui";
import { controlResourceSession, readResourceSessions } from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import { readHostResources } from "@/native/host_resources";
import { formatBytes } from "@/shared/lib/format";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  AgentDashboardContext,
  BottomBarModeContext,
  useBottomBarOpen,
} from "./bottom_bar_open_context";
import { localPagePath, navigationKey, useNavigationOwner } from "./shell_modes";
import { requestWorkspace, workspacePath } from "./workbench/workspaces/catalog";
import { WorkspaceStorage } from "./WorkspaceStorage";
import { validTerminalOrigin } from "./workbench/workspaces/inspector_ports";
import { revealDestination } from "./use_shell_navigation";
import { useResourceChats } from "./resource_chat_rows";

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
  const scope = navigationKey(account, profile, windowId, id);
  return <Resources key={scope} account={account} scope={scope} spaceId={id} />;
}

function Resources({
  account,
  scope,
  spaceId,
}: {
  account: string;
  scope: string;
  spaceId: string | null;
}) {
  const navigation = useContext(BottomBarModeContext);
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
  const chats = useResourceChats(
    account,
    open && navigation?.mode === "workbench" ? spaceId : null,
    (route) => {
      if (!active.current) return;
      setOpen(false);
      revealDestination(route, openView);
    },
  );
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
        open && navigation?.mode === "workbench" ? (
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
      chats={chats}
      busy={host.busy}
      readingSessions={terminals.busy}
      onRefresh={() => {
        host.refresh();
        terminals.refresh();
      }}
      onReveal={async (session) => {
        await controlResourceSession(scope, session, "reveal", () => active.current);
        if (!active.current) return;
        if (navigation?.mode === "terminal")
          revealDestination(localPagePath(spaceId, "terminal"), openView);
        else navigation?.switchMode("terminal");
      }}
      onEnd={(session) => controlResourceSession(scope, session, "end", () => active.current)}
    />
  );
}

export function PortsStatus() {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  if (!hasTauriInternals() || !account || (id && space?.id !== id)) return null;
  const scope = navigationKey(account, profile, windowId, id);
  return <ScopedPorts key={scope} scope={scope} />;
}

async function readPorts(scope: string, device: boolean) {
  const origins = await invoke<string[]>("project_terminal_ports", { modeScope: scope, device });
  return origins.filter(validTerminalOrigin);
}

function ScopedPorts({ scope }: { scope: string }) {
  const navigation = useContext(BottomBarModeContext);
  const [open, setOpen] = useState(false);
  const [device, setDevice] = useState(false);
  const read = useCallback(() => readPorts(scope, false), [scope]);
  const sample = useSample(read, open ? 10000 : 30000);
  const count = sample.value?.length;
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        setDevice(false);
      }}
    >
      <PopoverTrigger asChild>
        <Button
          variant="quiet"
          icon={Plug}
          aria-label={count === undefined ? "Ports" : `Ports, ${count} reported in Terminal`}
        >
          {count ?? "Ports"}
        </Button>
      </PopoverTrigger>
      <PopoverContent side="top" align="end" size="lg" aria-label="Local ports">
        <PopoverHeader title={device ? "This computer" : "Terminal ports"} />
        {device ? (
          <DevicePorts scope={scope} back={() => setDevice(false)} />
        ) : (
          <PortResults
            sample={sample}
            read={read}
            device={false}
            inspect={
              navigation?.mode === "workbench"
                ? () => {
                    setOpen(false);
                    requestWorkspace.run(scope, { kind: "inspector" });
                  }
                : undefined
            }
            toggle={() => setDevice(true)}
          />
        )}
      </PopoverContent>
    </Popover>
  );
}

// Only mount after an explicit request. Device-wide listeners never poll or
// contribute to the workspace count, and closing the popover discards them.
function DevicePorts({ scope, back }: { scope: string; back(): void }) {
  const read = useCallback(() => readPorts(scope, true), [scope]);
  const sample = useSample(read, 0);
  return <PortResults sample={sample} read={read} device toggle={back} />;
}

function PortResults({
  sample,
  read,
  device,
  toggle,
  inspect,
}: {
  sample: ReturnType<typeof useSample<string[]>>;
  read(): Promise<string[]>;
  device: boolean;
  toggle(): void;
  inspect?(): void;
}) {
  const { value, busy, refresh } = sample;
  const active = useRef(false);
  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  const act = async (origin: string, copy: boolean) => {
    try {
      const permitted = device || (await read()).includes(origin);
      if (!active.current) return;
      if (!permitted) {
        refresh();
        notify({ message: "This terminal link is no longer available." });
        return;
      }
      if (copy) {
        await navigator.clipboard.writeText(origin);
        notify({ message: "Link copied." });
      } else {
        await openExternalLink(origin);
      }
    } catch {
      if (!active.current) return;
      notify({
        message: copy ? "Couldn’t copy this link." : "Couldn’t open this link.",
        tone: "error",
      });
    }
  };
  return (
    <>
      <PopoverText>
        {device
          ? "Local TCP listeners across this computer. Some may not serve web pages."
          : "Local links reported by development servers in this workspace’s terminals. Servers may have stopped."}
      </PopoverText>
      <PopoverBody>
        {value?.length ? (
          value.map((origin) => (
            <div key={origin} className="flex min-w-0 items-center gap-1">
              <Text size="control" className="min-w-0 flex-1">
                {origin}
              </Text>
              <IconButton label={`Copy ${origin}`} onClick={() => void act(origin, true)}>
                <Copy />
              </IconButton>
              <IconButton label={`Open ${origin}`} onClick={() => void act(origin, false)}>
                <ExternalLink />
              </IconButton>
            </div>
          ))
        ) : busy ? (
          <PaneLoading inline label="Reading local ports" />
        ) : (
          <PopoverText>
            {value ? "No local ports reported." : "Port information is unavailable."}
          </PopoverText>
        )}
      </PopoverBody>
      <PopoverActions>
        {inspect && (
          <Button variant="quiet" onClick={inspect}>
            Inspector
          </Button>
        )}
        <Button variant="quiet" onClick={toggle}>
          {device ? "Terminal ports" : "This computer"}
        </Button>
        <Button icon={RefreshCw} variant="quiet" disabled={busy} onClick={refresh}>
          Refresh
        </Button>
      </PopoverActions>
    </>
  );
}
