// Orca hooks/app-commands/agent-dashboard-command + dashboard/AgentDashboardDrawer.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { AgentDashboard, notify, type DashboardAgent, type ResourceSession } from "@misty/ui";
import { controlResourceSession, readResourceSessions } from "@/features/agents";
import { setBrowserWebviewsSuspended, useSpaceWindowStore } from "@/features/app-windows";
import { useDashboardThreads, useWindowSpace } from "@/features/spaces";
import { claimShortcuts, shortcutBindingMatches, useShortcutHandler } from "@/features/shortcuts";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  AgentDashboardContext,
  BottomBarModeContext,
  useBottomBarOpen,
} from "./bottom_bar_open_context";
import { localPagePath, navigationKey, useNavigationOwner } from "./shell_modes";
import { revealDestination } from "./use_shell_navigation";

export function AgentDashboardHost({ children }: { children: ReactNode }) {
  return hasTauriInternals() ? <DesktopDashboard>{children}</DesktopDashboard> : children;
}

function DesktopDashboard({ children }: { children: ReactNode }) {
  const { account, profile, windowId } = useNavigationOwner();
  const spaceId = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const navigation = useContext(BottomBarModeContext);
  const enabled =
    !!account &&
    !!profile &&
    !!windowId &&
    (!spaceId || spaceId === space?.id) &&
    (navigation?.mode === "workbench" || navigation?.mode === "terminal");
  const scope = navigationKey(account, profile, windowId, spaceId);
  const [opened, setOpened] = useState<string>();
  const open = enabled && opened === scope;
  const close = useCallback(() => setOpened(undefined), []);
  const show = () => setOpened(scope);
  useLayoutEffect(() => {
    close();
    window.addEventListener(apiSessionInvalidEvent, close);
    return () => window.removeEventListener(apiSessionInvalidEvent, close);
  }, [scope, enabled, close]);
  // Keep the shortcut reachable even when Resources is unpinned. The
  // dialog handles its own close chord without binding global PTY input.
  useShortcutHandler("dashboard.toggle", open ? close : show, enabled);
  return (
    <AgentDashboardContext.Provider value={enabled ? { show, open } : undefined}>
      {children}
      {open && (
        <OpenDashboard
          key={scope}
          scope={scope}
          account={account}
          spaceId={spaceId}
          close={close}
        />
      )}
    </AgentDashboardContext.Provider>
  );
}

function OpenDashboard({
  scope,
  account,
  spaceId,
  close,
}: {
  scope: string;
  account: string;
  spaceId: string | null;
  close(): void;
}) {
  const active = useRef(false);
  const navigation = useContext(BottomBarModeContext);
  const openView = useBottomBarOpen();
  const [waiting, setWaiting] = useState(false);
  const [sessions, setSessions] = useState<ResourceSession[]>();
  const [failed, setFailed] = useState(false);
  const [revision, setRevision] = useState(0);
  const threads = useDashboardThreads(account, spaceId, (route) => {
    if (!active.current) return;
    close();
    revealDestination(route, openView);
  });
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
      if (navigation?.mode === "terminal")
        revealDestination(localPagePath(spaceId, "terminal"), openView);
      else navigation?.switchMode("terminal");
    } catch {
      if (active.current) {
        setWaiting(false);
        setRevision((value) => value + 1);
        notify({ tone: "error", message: "That terminal session is no longer available." });
      }
    }
  }

  const cards: DashboardAgent[] = [...threads.cards];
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
      busy={!sessions || threads.loading}
      blocked={waiting}
      failed={
        failed && threads.failed
          ? "Session status is unavailable."
          : failed
            ? "Terminal status is unavailable."
            : threads.failed
              ? "Thread status is unavailable."
              : undefined
      }
      onRefresh={() => {
        setRevision((value) => value + 1);
        threads.reload();
      }}
      onMore={threads.more}
      onClose={close}
    />
  );
}
