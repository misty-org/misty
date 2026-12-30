import { sessionDestination } from "@/desktop/shell/DesktopLayout/build-page/workspaces/open_workspace_session";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useShallow } from "zustand/react/shallow";
import { notify, type DashboardAgent, type ResourceSession } from "@misty/ui";
import { engineName } from "@misty/work/engines/engine_names";
import { controlResourceSession, readResourceSessions } from "@/features/agents";
import { setBrowserWebviewsSuspended, useSpaceWindowStore } from "@/features/app-windows";
import { useBotsStore, useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import { useWindowSpace } from "@/features/spaces";
import { claimShortcuts, shortcutBindingMatches, useShortcutHandler } from "@/features/shortcuts";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import {
  AgentDashboardContext,
  useBottomBarOpen,
} from "@/desktop/shell/DesktopLayout/bottom-bar/bottom_bar_open_context";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { revealDestination } from "@/desktop/shell/DesktopLayout/navbar/use_shell_navigation";
import {
  buildThreadPath,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import { lazyPart } from "@/shared/lib/LazyPart";

const AgentDashboard = lazyPart(() =>
  import("./agent_dashboard_view").then((m) => m.AgentDashboard),
);

export function AgentDashboardHost({ children }: { children: ReactNode }) {
  return hasTauriInternals() ? <DesktopDashboard>{children}</DesktopDashboard> : children;
}

function DesktopDashboard({ children }: { children: ReactNode }) {
  const { account, profile, windowId } = useNavigationOwner();
  const spaceId = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const enabled = !!account && !!profile && !!windowId && (!spaceId || spaceId === space?.id);
  const scope = globalScopeKey(account, profile, windowId);
  const [opened, setOpened] = useState<string>();
  const open = enabled && opened === scope;
  const close = useCallback(() => setOpened(undefined), []);
  const show = useCallback(() => setOpened(scope), [scope]);
  const dashboardContext = useMemo(
    () => (enabled ? { show, open } : undefined),
    [enabled, open, show],
  );
  useLayoutEffect(() => {
    close();
    window.addEventListener(apiSessionInvalidEvent, close);
    return () => window.removeEventListener(apiSessionInvalidEvent, close);
  }, [scope, enabled, close]);
  // Keep the shortcut reachable even when Resources is unpinned. The
  // dialog handles its own close chord without binding global PTY input.
  useShortcutHandler("dashboard.toggle", open ? close : show, enabled);
  return (
    <AgentDashboardContext.Provider value={dashboardContext}>
      {children}
      {open && <OpenDashboard key={scope} scope={scope} close={close} />}
    </AgentDashboardContext.Provider>
  );
}

function OpenDashboard({ scope, close }: { scope: string; close(): void }) {
  const active = useRef(false);
  const openView = useBottomBarOpen();
  const [waiting, setWaiting] = useState(false);
  const [sessions, setSessions] = useState<ResourceSession[]>();
  const [failed, setFailed] = useState(false);
  const [revision, setRevision] = useState(0);
  useLayoutEffect(() => {
    active.current = true;
    setBrowserWebviewsSuspended(true, "agent-dashboard");
    return () => {
      active.current = false;
      setBrowserWebviewsSuspended(false, "agent-dashboard");
    };
  }, []);
  useEffect(() => {
    let current = true;
    let pending = false;
    const refresh = async () => {
      if (!current || pending || document.hidden) return;
      pending = true;
      try {
        const rows = await readResourceSessions(scope);
        if (current) {
          setSessions(rows);
          setFailed(false);
        }
      } catch {
        if (current) {
          setSessions([]);
          setFailed(true);
        }
      } finally {
        pending = false;
      }
    };
    void refresh();
    const timer = window.setInterval(refresh, 3000);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      current = false;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [scope, revision]);

  async function reveal(session: ResourceSession) {
    if (!active.current || waiting) return;
    setWaiting(true);
    try {
      await controlResourceSession(scope, session, "reveal", () => active.current);
      if (!active.current) return;
      close();
      const route = sessionDestination(scope, session);
      if (route) revealDestination(route, openView);
      else
        notify({
          message: "This session has no open thread. Open a terminal in an agent’s side panel.",
        });
    } catch {
      if (active.current) {
        setWaiting(false);
        setRevision((value) => value + 1);
        notify({ tone: "error", message: "That terminal session is no longer available." });
      }
    }
  }

  const buildThreads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);
  const folderNameById = useMemo(() => new Map(repos.map((repo) => [repo.id, repo.name])), [repos]);
  const liveStatusByThread = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const thread of buildThreads) {
        const live = state.sessions[thread.id];
        if (!live?.activeRunId) continue;
        const activeRun = live.runs.find((item) => item.run.id === live.activeRunId);
        const requests =
          activeRun?.events.filter((event) => event.kind === "approval_request").length ?? 0;
        const decisions =
          activeRun?.events.filter((event) => event.kind === "approval_decision").length ?? 0;
        next[thread.id] = requests > decisions ? "needs_you" : "working";
      }
      return next;
    }),
  );
  const registryStatusByThread = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const thread of buildThreads) {
        const status = state.sessionsById[thread.id]?.status;
        if (status && status !== "idle") next[thread.id] = status;
      }
      return next;
    }),
  );
  const botsById = useBotsStore((state) => state.botsById);
  const botChats = useBotChats((state) => state.chats);
  const botWaiting = useBotChats((state) => state.waiting);

  const cards: DashboardAgent[] = [];
  for (const thread of buildThreads) {
    const status = liveStatusByThread[thread.id] ?? registryStatusByThread[thread.id] ?? "idle";
    if (!thread.started && status === "idle") continue;
    const lane: DashboardAgent["lane"] =
      status === "needs_you" ? "attention" : status === "working" ? "working" : "idle";
    cards.push({
      id: "build:" + thread.id,
      source: "thread",
      title: thread.title,
      agent: thread.engine ? engineName(thread.engine) : "Agent",
      detail: folderNameById.get(thread.folderId) ?? "Build",
      lane,
      onOpen: () => {
        close();
        revealDestination(buildThreadPath(thread.id), openView);
      },
    });
  }
  const waitingBotChatIds = new Set<string>();
  const now = Date.now();
  for (const item of botWaiting) {
    if (item.kind === "finished") continue;
    if (
      item.question &&
      (item.question.state !== "pending" || Date.parse(item.question.expires_at) <= now)
    ) {
      continue;
    }
    const bot = botsById[item.bot_id];
    if (bot) {
      waitingBotChatIds.add(item.conversation_id);
      cards.push({
        id: "bot:" + item.conversation_id,
        source: "thread",
        title: bot.name,
        agent: engineName(bot.provider),
        detail: bot.deviceName || "Bot",
        lane: "attention",
        onOpen: () => {
          close();
          revealDestination(botsPath({ bot: bot.botId, chat: item.conversation_id }), openView);
        },
      });
    } else if (item.question) {
      cards.push({
        id: "waiting:" + item.id,
        source: "thread",
        title: item.title || "Your agent",
        agent: "Agent",
        detail: "Build",
        lane: "attention",
        onOpen: () => {
          close();
          revealDestination(botsPath({ waiting: item.id }), openView);
        },
      });
    }
  }
  for (const chat of botChats) {
    if (chat.state !== "working" || chat.archived_at || waitingBotChatIds.has(chat.id)) continue;
    const bot = botsById[chat.bot_id];
    if (!bot) continue;
    cards.push({
      id: "bot:" + chat.id,
      source: "thread",
      title: bot.name,
      agent: engineName(bot.provider),
      detail: bot.deviceName || "Bot",
      lane: "working",
      onOpen: () => {
        close();
        revealDestination(botsPath({ bot: bot.botId, chat: chat.id }), openView);
      },
    });
  }
  for (const session of sessions ?? []) {
    if (!session.agent || session.state === "unknown") continue;
    cards.push({
      id: "terminal:" + session.id,
      source: "terminal",
      title: session.label,
      agent: session.agent,
      detail: session.workspace,
      lane: session.state === "blocked" ? "attention" : session.state,
      onOpen: () => void reveal(session),
    });
  }
  const shortcutRef = useCallback(
    (node: HTMLDivElement | null) => {
      if (!node) return;
      const matches = (event: KeyboardEvent) =>
        !event.defaultPrevented &&
        !event.isComposing &&
        event.keyCode !== 229 &&
        !event.getModifierState("AltGraph") &&
        shortcutBindingMatches("dashboard.toggle", event);
      const unclaim = claimShortcuts(
        node,
        (event) =>
          matches(event) ||
          (event.code === "KeyK" &&
            (event.metaKey || event.ctrlKey) &&
            !event.altKey &&
            !event.shiftKey),
      );
      const toggle = (event: KeyboardEvent) => {
        if (!matches(event)) return;
        event.preventDefault();
        event.stopPropagation();
        if (!event.repeat) close();
      };
      node.addEventListener("keydown", toggle, true);
      return () => {
        node.removeEventListener("keydown", toggle, true);
        unclaim();
      };
    },
    [close],
  );

  return (
    <AgentDashboard
      shortcutRef={shortcutRef}
      cards={cards}
      busy={!sessions}
      blocked={waiting}
      failed={failed ? "Terminal status is unavailable." : undefined}
      onRefresh={() => setRevision((value) => value + 1)}
      onClose={close}
    />
  );
}
