import { useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Bot,
  FileCode2,
  FileDiff,
  FileSpreadsheet,
  FileText,
  GitBranch,
  GitMerge,
  GitPullRequest,
  Globe,
  Hash,
  LayoutGrid,
  MessageSquare,
  PenTool,
  Presentation,
  Puzzle,
  ShieldCheck,
  Smartphone,
  SquareTerminal,
  Users,
} from "lucide-react";
import {
  Button,
  ChoiceGroup,
  EmptyState,
  NavRow,
  NavRowLabel,
  Text,
  notify,
  type ResourceSession,
} from "@misty/ui";
import {
  openWorkspaceAgent,
  TerminalView,
  useTerminalChat,
  type TerminalAgentId,
} from "@/features/agents";
import { PluginPanelHost, usePluginPanels } from "@/features/plugins";
import { openRouteEvent } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";
import {
  setWorktreeTabTarget,
  setWorktreeTabViewMode,
  type AgentTabViewMode,
  type WorktreeTab,
  type WorktreeTabKind,
} from "./workspace_tab_groups";
import {
  createExecutionPeerConnector,
  openExecutionHostTerminal,
  parsePairedTarget,
} from "./execution_host_terminal";

export function worktreeTabIcon(kind: WorktreeTabKind) {
  switch (kind) {
    case "terminal":
      return SquareTerminal;
    case "editor":
      return FileCode2;
    case "diff":
      return FileDiff;
    case "conflict-review":
      return GitMerge;
    case "check-details":
      return ShieldCheck;
    case "git-graph":
      return GitBranch;
    case "pull-request":
      return GitPullRequest;
    case "agent-session":
      return Bot;
    case "browser":
      return Globe;
    case "simulator":
      return Smartphone;
    case "room":
      return Users;
    case "plugin-panel":
      return Puzzle;
    case "doc":
      return FileText;
    case "sheet":
      return FileSpreadsheet;
    case "slide":
      return Presentation;
    case "canvas":
      return LayoutGrid;
    case "whiteboard":
      return PenTool;
    case "channel":
      return Hash;
    case "dm":
      return MessageSquare;
  }
}

const VIEW_MODES = [
  { value: "chat", label: "Chat" },
  { value: "terminal", label: "Terminal" },
] as const;

function AttachedAgentSession({
  scope,
  workspaceId,
  groupId,
  tab,
  folder,
  onCloseTab,
}: {
  scope: string;
  workspaceId: string;
  groupId: string;
  tab: WorktreeTab;
  folder: string;
  onCloseTab(): void;
}) {
  const terminalId = tab.target!;
  const viewMode: AgentTabViewMode = tab.viewMode ?? "chat";
  const chat = useTerminalChat(scope, { focusedId: terminalId, folder });

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface-panel)] px-2">
        <Text size="meta" tone="muted">
          {tab.title}
        </Text>
        <ChoiceGroup<AgentTabViewMode>
          track="tabs"
          label="Agent session view"
          value={viewMode}
          options={VIEW_MODES}
          onChange={(next) => {
            setWorktreeTabViewMode(scope, workspaceId, groupId, tab.id, next);
            if (next === "chat" && !chat.actions.showingChat) chat.actions.toggleNativeChat?.();
            if (next === "terminal" && chat.actions.showingChat) chat.actions.toggleNativeChat?.();
          }}
        />
      </div>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <TerminalView
          id={terminalId}
          cwd={folder}
          modeScope={scope}
          attachOnly
          projection={viewMode === "chat" ? chat.view : null}
          onCloseTab={onCloseTab}
          onGone={() => setWorktreeTabTarget(scope, workspaceId, groupId, tab.id, undefined)}
        />
      </div>
    </div>
  );
}

export function WorkspaceTabContent({
  scope,
  workspaceId,
  workspaceName,
  groupId,
  tab,
  folder,
  executionHostId = "local",
  sessions,
  onCloseTab,
  onOpenExplorer,
  onOpenReview,
  onStartTerminal,
  onOpenSimulator,
}: {
  scope: string;
  workspaceId: string;
  workspaceName?: string;
  groupId: string;
  tab: WorktreeTab;
  folder?: string;
  executionHostId?: string;
  sessions: readonly ResourceSession[];
  onCloseTab(): void;
  onOpenExplorer?(): void;
  onOpenReview?(): void;
  onStartTerminal?(): Promise<string | undefined>;
  onOpenSimulator?(): void;
}) {
  const [busy, setBusy] = useState(false);
  const pluginPanels = usePluginPanels();
  const mounted = useRef(false);
  const executionPeer = useMemo(
    () => createExecutionPeerConnector(scope, tab.target),
    [scope, tab.target],
  );
  const isRemoteHost = Boolean(executionHostId && executionHostId !== "local");
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  async function startTerminal() {
    if (busy) return;
    if (!isRemoteHost && !onStartTerminal) return;
    setBusy(true);
    try {
      if (isRemoteHost) {
        const opened = await openExecutionHostTerminal(scope, executionHostId, folder);
        if (opened.id && mounted.current) {
          setWorktreeTabTarget(scope, workspaceId, groupId, tab.id, opened.id, opened.title);
        }
      } else if (onStartTerminal) {
        const id = await onStartTerminal();
        if (id && mounted.current) {
          setWorktreeTabTarget(scope, workspaceId, groupId, tab.id, id, "Terminal");
        }
      }
    } catch (error) {
      if (mounted.current) {
        notify({
          tone: "error",
          message: error instanceof Error ? error.message : String(error),
        });
      }
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  async function startAgent(engine: TerminalAgentId, label: string) {
    if (busy || !folder) return;
    setBusy(true);
    try {
      const id = await openWorkspaceAgent(scope, folder, engine, () => mounted.current);
      if (id && mounted.current) {
        setWorktreeTabTarget(scope, workspaceId, groupId, tab.id, id, label);
      }
    } catch (error) {
      if (mounted.current) {
        notify({
          tone: "error",
          message: error instanceof Error ? error.message : String(error),
        });
      }
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  if (tab.kind === "terminal") {
    if (tab.target && hasTauriInternals()) {
      const paired = parsePairedTarget(tab.target);
      return (
        <TerminalView
          id={paired?.id ?? tab.target}
          cwd={paired?.folder ?? folder ?? ""}
          modeScope={scope}
          attachOnly
          connectPeer={executionPeer?.connectPeer}
          pairedHerdr={executionPeer?.pairedHerdr}
          onCloseTab={onCloseTab}
          onGone={() => setWorktreeTabTarget(scope, workspaceId, groupId, tab.id, undefined)}
        />
      );
    }
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-4 p-6">
        <div className="flex w-full max-w-sm flex-col gap-3">
          <Text size="body" weight="semibold">
            Workspace terminal
          </Text>
          {isRemoteHost && (
            <Text size="meta" tone="muted">
              {`Host: ${executionHostId.replace(/^(?:ssh|device):/, "")}`}
            </Text>
          )}
          <div className="flex gap-2">
            {(onStartTerminal || isRemoteHost) && (
              <Button
                variant="primary"
                icon={SquareTerminal}
                disabled={busy}
                onClick={() => void startTerminal()}
              >
                New terminal
              </Button>
            )}
            <Button
              variant="secondary"
              onClick={() =>
                window.dispatchEvent(
                  new CustomEvent(openRouteEvent, {
                    detail: { route: globalPagePath("terminal") },
                  }),
                )
              }
            >
              Open Shell
            </Button>
          </div>
          {sessions.length > 0 && (
            <div className="flex flex-col gap-1">
              <Text size="meta" tone="muted">
                Running sessions
              </Text>
              {sessions.map((session) => (
                <NavRow
                  key={session.id}
                  onClick={() =>
                    setWorktreeTabTarget(
                      scope,
                      workspaceId,
                      groupId,
                      tab.id,
                      session.id,
                      session.label || "Terminal",
                    )
                  }
                >
                  <SquareTerminal />
                  <NavRowLabel>{session.label || session.id}</NavRowLabel>
                </NavRow>
              ))}
            </div>
          )}
        </div>
      </div>
    );
  }

  if (tab.kind === "agent-session") {
    if (tab.target && hasTauriInternals()) {
      return (
        <AttachedAgentSession
          scope={scope}
          workspaceId={workspaceId}
          groupId={groupId}
          tab={tab}
          folder={folder ?? ""}
          onCloseTab={onCloseTab}
        />
      );
    }
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-4 p-6">
        <div className="flex w-full max-w-sm flex-col gap-3">
          <Text size="body" weight="semibold">
            Agent session
          </Text>
          <Text size="meta" tone="muted" wrap>
            {folder
              ? "Start an agent CLI in this worktree or attach to a running session. You can toggle between Chat and Terminal without stopping the session."
              : "Link a local folder to launch an agent CLI in this workspace."}
          </Text>
          <div className="flex flex-wrap gap-2">
            <Button
              variant="primary"
              icon={Bot}
              disabled={busy || !folder}
              onClick={() => void startAgent("claude", "Claude Code")}
            >
              Claude Code
            </Button>
            <Button
              variant="secondary"
              icon={Bot}
              disabled={busy || !folder}
              onClick={() => void startAgent("codex", "Codex")}
            >
              Codex
            </Button>
          </div>
          {sessions.length > 0 && (
            <div className="flex flex-col gap-1">
              <Text size="meta" tone="muted">
                Running sessions
              </Text>
              {sessions.map((session) => (
                <NavRow
                  key={session.id}
                  onClick={() =>
                    setWorktreeTabTarget(
                      scope,
                      workspaceId,
                      groupId,
                      tab.id,
                      session.id,
                      session.label || "Agent",
                    )
                  }
                >
                  <Bot />
                  <NavRowLabel>{session.label || session.id}</NavRowLabel>
                </NavRow>
              ))}
            </div>
          )}
        </div>
      </div>
    );
  }

  if (tab.kind === "plugin-panel") {
    const panel = pluginPanels.find((entry) => entry.panelKey === tab.target);
    if (panel) {
      return (
        <div className="flex min-h-0 flex-1 flex-col">
          <PluginPanelHost panel={panel} />
        </div>
      );
    }
    return (
      <EmptyState
        icon={Puzzle}
        title={tab.title}
        line="Install or enable this plugin to view its panel."
      />
    );
  }

  return (
    <EmptyState
      icon={worktreeTabIcon(tab.kind)}
      title={tab.title}
      line={tab.target || `${tab.kind} tab${workspaceName ? ` in ${workspaceName}` : ""}`}
      action={
        tab.kind === "editor" && onOpenExplorer
          ? { label: "Open explorer", onClick: onOpenExplorer }
          : tab.kind === "diff" && onOpenReview
            ? { label: "Review changes", onClick: onOpenReview }
            : tab.kind === "simulator" && onOpenSimulator
              ? { label: "Open simulator", onClick: onOpenSimulator }
              : undefined
      }
    />
  );
}
