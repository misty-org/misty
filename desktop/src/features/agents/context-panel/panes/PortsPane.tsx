import { useCallback, useEffect, useMemo, useState } from "react";
import { Copy, ExternalLink, Globe, Radar, RotateCw, Server } from "lucide-react";
import {
  Badge,
  EmptyState,
  FieldError,
  FramedBar,
  IconButton,
  ListRow,
  MenuItem,
  notify,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  RowTools,
  Text,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { browserAvailable } from "@/shared/platform/os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useWorkspaceViewId } from "@/features/app-windows";
import { openLocalUrlInBrowser } from "@/features/browser";
import { setBrowserExpanded } from "@/features/agents/agent-browser/agent_browser_store";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { useTerminalLive } from "@/features/agents/context-panel/terminal/terminal_live";
import {
  parseLocalOrigin,
  syncTerminalPortsFromHost,
  useTerminalPorts,
} from "@/features/agents/context-panel/terminal/terminal_ports";
import {
  terminalChatKey,
  terminalPanes,
  terminalTabTitle,
  useTerminalStore,
  type TerminalTab,
} from "@/features/agents/context-panel/terminal/terminal_store";
import { ForwardedPorts, PortForwardForm } from "./PortForwards";
import { portErrorText, usePortForwards } from "./use_port_forwards";

export interface PortShellRef {
  id: string;
  title: string;
  folder: string;
}

interface PortReportRow {
  terminalId?: unknown;
  origin?: unknown;
}

interface ListedServer {
  key: string;
  origin: string;
  host: string;
  port: number;
  terminalLabel?: string;
}

const NO_TABS: TerminalTab[] = [];

function validModeShellId(id: string): boolean {
  return id.startsWith("mode-terminal-") && id.length > 14 && id.length <= 160;
}

/** Lists local dev servers detected from terminals and opens them directly in Misty's Browser. */
export default function PortsPane({
  conversationId,
  modeScope,
  shells,
}: {
  conversationId: string;
  modeScope?: string;
  shells?: readonly PortShellRef[];
}) {
  const viewId = useWorkspaceViewId();
  const terminalChat = terminalChatKey(conversationId, viewId);
  const chatTabs = useTerminalStore((state) => state.tabsByChat[terminalChat] ?? NO_TABS);
  const detectedByTerminal = useTerminalPorts((state) => state.byTerminal);
  const liveTerminals = useTerminalLive((state) => state.byId);

  const [hostOrigins, setHostOrigins] = useState<string[]>([]);
  const [computerOrigins, setComputerOrigins] = useState<string[]>([]);
  const [scannedComputer, setScannedComputer] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { forwards, loadForwards, stopForward } = usePortForwards();

  const shellLabelById = useMemo(() => {
    const map = new Map<string, string>();
    shells?.forEach((shell, index) => {
      const live = liveTerminals[shell.id];
      const base =
        live?.customLabel ||
        live?.title ||
        (shell.title === "Terminal" && index > 0 ? `Terminal ${index + 1}` : shell.title);
      map.set(shell.id, base);
    });
    chatTabs.forEach((tab, index) => {
      for (const pane of terminalPanes(tab)) {
        const live = liveTerminals[pane.id];
        map.set(pane.id, live?.customLabel || terminalTabTitle(tab, index, live?.title));
      }
    });
    return map;
  }, [chatTabs, liveTerminals, shells]);

  const shellIds = useMemo(() => {
    const ids = new Set<string>();
    shells?.forEach((shell) => ids.add(shell.id));
    chatTabs.forEach((tab) => {
      for (const pane of terminalPanes(tab)) ids.add(pane.id);
    });
    return Array.from(ids);
  }, [chatTabs, shells]);

  const modeShellIds = useMemo(() => shellIds.filter(validModeShellId), [shellIds]);

  const refreshPorts = useCallback(async () => {
    if (!hasTauriInternals() || !modeScope) return;
    setRefreshing(true);
    setError(null);
    try {
      if (modeShellIds.length > 0) {
        const reports = await invoke<unknown>("project_terminal_ports", {
          modeScope,
          device: false,
          terminalIds: modeShellIds,
        });
        const grouped = new Map<string, string[]>();
        for (const id of modeShellIds) grouped.set(id, []);
        if (Array.isArray(reports)) {
          for (const row of reports as PortReportRow[]) {
            if (typeof row?.terminalId === "string" && typeof row?.origin === "string") {
              grouped.get(row.terminalId)?.push(row.origin);
            }
          }
        }
        for (const [id, origins] of grouped) {
          if (origins.length > 0) syncTerminalPortsFromHost(id, origins, shellLabelById.get(id));
        }
        setHostOrigins([]);
      } else {
        const origins = await invoke<unknown>("project_terminal_ports", {
          modeScope,
          device: false,
        });
        setHostOrigins(
          Array.isArray(origins)
            ? origins.filter((item): item is string => typeof item === "string")
            : [],
        );
      }
    } catch (reason) {
      setError(portErrorText(reason));
    } finally {
      setRefreshing(false);
    }
  }, [modeScope, modeShellIds, shellLabelById]);

  const scanComputer = useCallback(async () => {
    if (!hasTauriInternals() || !modeScope) return;
    setScanning(true);
    setError(null);
    try {
      const origins = await invoke<unknown>("project_terminal_ports", {
        modeScope,
        device: true,
      });
      setComputerOrigins(
        Array.isArray(origins)
          ? origins.filter((item): item is string => typeof item === "string")
          : [],
      );
      setScannedComputer(true);
    } catch (reason) {
      setError(portErrorText(reason));
    } finally {
      setScanning(false);
    }
  }, [modeScope]);

  useEffect(() => {
    void refreshPorts();
  }, [refreshPorts]);

  const terminalServers = useMemo<ListedServer[]>(() => {
    const byOrigin = new Map<string, ListedServer>();
    const ownedSet = new Set(shellIds);
    const terminalEntries =
      ownedSet.size > 0
        ? Object.entries(detectedByTerminal).filter(([id]) => ownedSet.has(id))
        : Object.entries(detectedByTerminal);
    for (const [terminalId, list] of terminalEntries) {
      const live = liveTerminals[terminalId];
      const terminalLabel =
        shellLabelById.get(terminalId) || live?.customLabel || live?.title || undefined;
      for (const entry of list) {
        if (!byOrigin.has(entry.origin)) {
          byOrigin.set(entry.origin, {
            key: `${terminalId}:${entry.origin}`,
            origin: entry.origin,
            host: entry.host,
            port: entry.port,
            terminalLabel: terminalLabel ?? entry.label,
          });
        }
      }
    }
    for (const raw of hostOrigins) {
      const parsed = parseLocalOrigin(raw);
      if (parsed && !byOrigin.has(parsed.origin)) {
        byOrigin.set(parsed.origin, {
          key: `host:${parsed.origin}`,
          origin: parsed.origin,
          host: parsed.host,
          port: parsed.port,
          terminalLabel: "Terminal",
        });
      }
    }
    return Array.from(byOrigin.values()).sort((a, b) => a.port - b.port);
  }, [detectedByTerminal, hostOrigins, liveTerminals, shellIds, shellLabelById]);

  const otherServers = useMemo<ListedServer[]>(() => {
    const known = new Set(terminalServers.map((item) => item.origin));
    const list: ListedServer[] = [];
    for (const raw of computerOrigins) {
      const parsed = parseLocalOrigin(raw);
      if (!parsed || known.has(parsed.origin)) continue;
      known.add(parsed.origin);
      list.push({
        key: `computer:${parsed.origin}`,
        origin: parsed.origin,
        host: parsed.host,
        port: parsed.port,
        terminalLabel: "This computer",
      });
    }
    return list.sort((a, b) => a.port - b.port);
  }, [computerOrigins, terminalServers]);

  const openInBrowser = useCallback(
    (origin: string) => {
      if (!browserAvailable()) {
        void openExternalLink(origin).catch(() =>
          notify({ message: "Couldn't open that address.", tone: "error" }),
        );
        return;
      }
      openLocalUrlInBrowser(origin);
      setBrowserExpanded(chatKey(conversationId), false);
      useSidePanel.getState().open("browser");
    },
    [conversationId],
  );

  const copyOrigin = useCallback((origin: string) => {
    void navigator.clipboard
      .writeText(origin)
      .then(() => notify({ message: "Copied server address." }))
      .catch(() => notify({ message: "Couldn't copy the address.", tone: "error" }));
  }, []);

  const renderServerRows = (list: readonly ListedServer[]) =>
    list.map((server) => (
      <ListRow
        key={server.key}
        label={`${server.host}:${server.port}`}
        description={
          server.terminalLabel ? `${server.origin}, ${server.terminalLabel}` : server.origin
        }
        badge={
          <Badge tone="green" className="tabular-nums">
            :{server.port}
          </Badge>
        }
        onOpen={() => openInBrowser(server.origin)}
        trailing={
          <RowTools reveal="hover">
            <IconButton label="Open in Browser" onClick={() => openInBrowser(server.origin)}>
              <Globe />
            </IconButton>
            <IconButton label="Copy address" onClick={() => copyOrigin(server.origin)}>
              <Copy />
            </IconButton>
          </RowTools>
        }
        menu={
          <>
            <MenuItem
              icon={Globe}
              label="Open in Browser"
              onSelect={() => openInBrowser(server.origin)}
            />
            <MenuItem icon={Copy} label="Copy address" onSelect={() => copyOrigin(server.origin)} />
            <MenuItem
              icon={ExternalLink}
              label="Open in default browser"
              onSelect={() =>
                void openExternalLink(server.origin).catch(() =>
                  notify({ message: "Couldn't open that address.", tone: "error" }),
                )
              }
            />
          </>
        }
      />
    ));

  const hasAny = terminalServers.length > 0 || otherServers.length > 0;
  const loadingFirst = refreshing && !hasAny;

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <FramedBar
        size="tools"
        aria-label="Local servers"
        className="border-b"
        start={
          <Text size="control" tone="bright">
            Local servers
          </Text>
        }
      >
        {hasTauriInternals() && modeScope ? (
          <IconButton
            label="Scan this computer for listening ports"
            disabled={scanning}
            onClick={() => void scanComputer()}
          >
            <Radar />
          </IconButton>
        ) : null}
        <IconButton
          label="Refresh ports"
          disabled={refreshing}
          onClick={() => {
            void refreshPorts();
            void loadForwards();
          }}
        >
          <RotateCw />
        </IconButton>
      </FramedBar>
      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
        {error ? <FieldError message={error} /> : null}
        {hasTauriInternals() ? <PortForwardForm onStarted={loadForwards} /> : null}
        {forwards.length > 0 ? (
          <ForwardedPorts
            forwards={forwards}
            onOpen={openInBrowser}
            onStop={(id) => void stopForward(id)}
          />
        ) : null}
        {loadingFirst ? (
          <PaneLoading label="Looking for local servers" what="local servers" />
        ) : !hasAny ? (
          <EmptyState
            icon={Server}
            title="No local servers detected"
            line={
              scannedComputer
                ? "Start a dev server in a terminal and its address will appear here."
                : "Start a dev server in a terminal, or scan this computer for listening ports."
            }
            action={{
              label: "Open terminal",
              onClick: () => useSidePanel.getState().open("terminal"),
            }}
          />
        ) : (
          <RowGroupStack>
            {terminalServers.length > 0 ? (
              <RowGroupSection title="From terminals" count={terminalServers.length}>
                {renderServerRows(terminalServers)}
              </RowGroupSection>
            ) : null}
            {otherServers.length > 0 ? (
              <RowGroupSection title="Other local servers" count={otherServers.length}>
                {renderServerRows(otherServers)}
              </RowGroupSection>
            ) : null}
          </RowGroupStack>
        )}
      </div>
    </div>
  );
}
