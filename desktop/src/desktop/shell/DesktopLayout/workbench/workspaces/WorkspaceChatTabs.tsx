import { useLayoutEffect, useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  PaneLoading,
  TabStrip,
  type ResourceSession,
  type TabStripTab,
} from "@misty/ui";
import { Grid2x2Plus, MessageSquare, Plus, Settings, SquareTerminal } from "lucide-react";
import { hasChat } from "@misty/work/engines/engine_names";
import { useShallow } from "zustand/react/shallow";
import { engineIcon } from "./WorkspaceEngineIcon";
import { isWorkspaceAgentSession } from "./workspace_sessions";
import type { WorkspaceAgentLauncher } from "./use_workspace_agent_launcher";
import type { useChatDrafts } from "./use_chat_drafts";
import { leaveWorkspaceSession, type WorkspaceSession } from "./workspace_session_view";
import { useTerminalTabs } from "./agent_terminal_tabs";
import { useSessionRegistry } from "@/features/sessions";
import { useWorkspaceThreadsStore } from "@/features/sessions/workspace_threads_store";

/** The shell's tab strip, scoped to the agents attached to this workspace. */
export function WorkspaceChatTabs(props: {
  scope: string;
  workspaceId: string;
  name: string;
  sessions: readonly ResourceSession[];
  active?: WorkspaceSession;
  busy: boolean;
  launcher: WorkspaceAgentLauncher;
  onManageEngines(): void;
  chats: ReturnType<typeof useChatDrafts>;
  focusComposer(): void;
  onSelect(session: ResourceSession): void;
  /** Opens a chat in a new quadrant of the chat area. Left out when it is already in four. */
  onDock?(session: ResourceSession): void;
  /**
   * Opens a new tab that is the agent's own CLI in its terminal, instead of a chat. With it the
   * New chat menu asks which of the two the tab is to be. Left out where a tab can only be a chat.
   */
  onStartTerminal?(engine: WorkspaceAgentLauncher["options"][number]["value"]): void;
}) {
  const { chats, launcher, active } = props;
  const activeThreadId = useWorkspaceThreadsStore(
    (s) => s.activeThreadByWorkspace[props.workspaceId] ?? "",
  );
  const openTabsForThread = useWorkspaceThreadsStore((s) =>
    activeThreadId ? s.openTabsByThread[activeThreadId] : undefined,
  );
  const threadBySession = useWorkspaceThreadsStore((s) => s.threadBySession);
  const target = active?.target;
  const agents = props.sessions.filter((item) => {
    if (!isWorkspaceAgentSession(item)) return false;
    if (chats.closed.has(item.id) && item.id !== target) return false;
    if (activeThreadId && threadBySession[item.id] && threadBySession[item.id] !== activeThreadId) {
      return false;
    }
    if (openTabsForThread && threadBySession[item.id] === activeThreadId) {
      return openTabsForThread.includes(item.id) || item.id === target;
    }
    return true;
  });
  function tabEngine(engine?: string | null, label?: string) {
    if (engine) return engine;
    const trimmed = label?.trim().toLowerCase();
    if (!trimmed) return undefined;
    return launcher.options.find((item) => item.label.trim().toLowerCase() === trimmed)?.value;
  }
  // A chat's label is often its title, so the agent comes from the chat itself first.
  const providers = useSessionRegistry(
    useShallow((s) => agents.map((item) => item.agent || s.findByRuntimeId(item.id)?.provider)),
  );
  const activeProvider = useSessionRegistry((s) =>
    active ? active.provider || s.findByRuntimeId(active.target)?.provider : undefined,
  );
  // A terminal names itself after whatever its program sets, often the folder. A tab that is an
  // agent's CLI is named after the agent instead, as its chat would be.
  const terminalTabs = useTerminalTabs();
  const agentName = (engine?: string | null) =>
    launcher.options.find((option) => option.value === engine)?.label;
  const rawTabs: TabStripTab[] = agents.map((item, index) => ({
    id: item.id,
    icon: engineIcon(
      tabEngine(providers[index] || (item.id === target ? activeProvider : undefined), item.label),
    ),
    label:
      (terminalTabs.includes(item.id) ? agentName(providers[index] || item.agent) : undefined) ||
      item.label ||
      item.agent ||
      "Agent",
    menu: props.onDock ? (
      <MenuItem icon={Grid2x2Plus} label="Open in a split" onSelect={() => props.onDock?.(item)} />
    ) : undefined,
  }));
  if (active && !rawTabs.some((item) => item.id === active.target)) {
    rawTabs.push({
      id: active.target,
      label: active.title || "Agent",
      icon: engineIcon(tabEngine(activeProvider, active.title)),
    });
  }
  for (const draft of chats.drafts) {
    const name =
      launcher.options.find((item) => item.value === draft.engine)?.label ?? draft.engine;
    rawTabs.push({
      id: draft.id,
      label: name,
      icon: engineIcon(draft.engine),
    });
  }
  const orderKey = `${props.scope}:${props.workspaceId}.tab-order`;
  const [order, setOrder] = useState<string[]>(() => {
    try {
      const saved: unknown = JSON.parse(sessionStorage.getItem(orderKey) ?? "[]");
      return Array.isArray(saved) ? saved.filter((id): id is string => typeof id === "string") : [];
    } catch {
      return [];
    }
  });
  useLayoutEffect(() => {
    try {
      if (order.length) sessionStorage.setItem(orderKey, JSON.stringify(order.slice(-100)));
      else sessionStorage.removeItem(orderKey);
    } catch {
      // Keep order in memory when storage is unavailable.
    }
  }, [orderKey, order]);
  const tabs: TabStripTab[] = rawTabs.sort((a, b) => {
    const ai = order.indexOf(a.id);
    const bi = order.indexOf(b.id);
    if (ai < 0 && bi < 0) return 0;
    if (ai < 0) return 1;
    if (bi < 0) return -1;
    return ai - bi;
  });
  const selectedId = target ?? chats.current?.id ?? "";
  function focusDraft() {
    if (active) leaveWorkspaceSession(props.scope, props.workspaceId, true);
    props.focusComposer();
  }
  function select(id: string) {
    if (props.busy) return;
    const session = agents.find((item) => item.id === id);
    if (session) return props.onSelect(session);
    if (chats.drafts.some((draft) => draft.id === id)) {
      chats.select(id);
      focusDraft();
    }
  }
  function close(id: string) {
    if (props.busy) return;
    const index = tabs.findIndex((item) => item.id === id);
    if (index < 0) return;
    if (chats.drafts.some((draft) => draft.id === id)) chats.remove(id);
    else {
      // Closing a tab ONLY hides it from the tab bar; it never stops or deletes the conversation.
      chats.detach(id);
      if (activeThreadId) {
        useWorkspaceThreadsStore.getState().closeTab(activeThreadId, id);
      }
    }
    if (id !== selectedId) return;
    const next = tabs[index + 1] ?? tabs[index - 1];
    if (next) select(next.id);
    else if (active) leaveWorkspaceSession(props.scope, props.workspaceId, true);
  }
  const chatRow = (option: WorkspaceAgentLauncher["options"][number]) => (
    <MenuItem
      key={option.value}
      label={option.label}
      icon={engineIcon(option.value)}
      onSelect={() => {
        const created = chats.create(option.value);
        if (activeThreadId && typeof created === "string") {
          useWorkspaceThreadsStore.getState().assignSessionToThread(created, activeThreadId);
        }
        focusDraft();
      }}
    />
  );
  // An agent with no chat is only ever its terminal, so it is not offered as a chat.
  const chatOptions = launcher.options.filter((option) => hasChat(option.value));
  return (
    <TabStrip
      inline
      label={props.name + " chats"}
      tabs={tabs.map((tab) => ({
        ...tab,
        closeLabel: props.busy ? undefined : "Close " + tab.label,
      }))}
      active={selectedId}
      onClose={close}
      onSelect={select}
      onReorder={(id, index) => {
        const ids = tabs.map((tab) => tab.id);
        const from = ids.indexOf(id);
        if (from < 0) return;
        const clamped = Math.max(0, Math.min(ids.length - 1, index));
        if (from === clamped) return;
        const next = [...ids];
        next.splice(from, 1);
        next.splice(clamped, 0, id);
        setOrder(next);
      }}
      after={
        <DropdownMenu onOpenChange={launcher.discover}>
          <MenuTrigger iconOnly label="New chat" icon={Plus} disabled={props.busy} />
          <DropdownMenuContent align="start">
            {props.onStartTerminal ? (
              <>
                <MenuSubmenu icon={MessageSquare} label="Chat" disabled={!chatOptions.length}>
                  {chatOptions.map(chatRow)}
                </MenuSubmenu>
                <MenuSubmenu icon={SquareTerminal} label="TUI" disabled={!launcher.options.length}>
                  {launcher.options.map((option) => (
                    <MenuItem
                      key={option.value}
                      label={option.label}
                      icon={engineIcon(option.value)}
                      onSelect={() => props.onStartTerminal?.(option.value)}
                    />
                  ))}
                </MenuSubmenu>
              </>
            ) : (
              launcher.options.map(chatRow)
            )}
            {launcher.loading || launcher.discovering ? (
              <PaneLoading row label="Checking installed agents" className="px-2" />
            ) : !launcher.options.length ? (
              <MenuItem disabled label="No installed agents found" />
            ) : null}
            <MenuSeparator />
            <MenuItem label="Manage engines" icon={Settings} onSelect={props.onManageEngines} />
          </DropdownMenuContent>
        </DropdownMenu>
      }
    />
  );
}
