import { useEffect, useRef, type RefObject } from "react";
import { useShortcutHandler, useShortcutLabel } from "@features/settings/shortcuts";
import {
  setBrowserExpanded,
  useAgentBrowser,
} from "@features/agents/agent-browser/agentBrowserStore";
import { chatKey } from "@features/agents/conversations/state/draftChat";
import { useBrowserLog } from "@features/agents/browser-log/browserLogStore";
import { useOpenHelper } from "@features/agents/conversations/view/openHelper";
import { usePanelShortcuts } from "./usePanelShortcuts";
import { chatToolInfo } from "./chatToolsHelpers";
import { openMemory, useSidePanel, type ChatPane, type ChatTool } from "./sidePanelStore";

export function useToolShortcuts(): Record<Exclude<ChatTool, "memory"> | "toolkit", string> {
  return {
    toolkit: useShortcutLabel("rightPanel.toggle"),
    activity: useShortcutLabel(chatToolInfo.activity.command),
    changes: useShortcutLabel(chatToolInfo.changes.command),
    prs: useShortcutLabel(chatToolInfo.prs.command),
    browser: useShortcutLabel(chatToolInfo.browser.command),
    files: useShortcutLabel(chatToolInfo.files.command),
    terminal: useShortcutLabel(chatToolInfo.terminal.command),
    ports: useShortcutLabel(chatToolInfo.ports.command),
    machine: useShortcutLabel(chatToolInfo.machine.command),
    swarm: useShortcutLabel(chatToolInfo.swarm.command),
    tasks: useShortcutLabel(chatToolInfo.tasks.command),
    simulator: useShortcutLabel(chatToolInfo.simulator.command),
  };
}

export function useChatToolShortcuts(shown: RefObject<HTMLElement | null>, active: boolean) {
  usePanelShortcuts(shown, active);
  const visible = () =>
    active && Boolean(shown.current?.isConnected && shown.current.getClientRects().length);
  useShortcutHandler(
    chatToolInfo.activity.command,
    () => useSidePanel.getState().toggleActivity(),
    visible,
  );
  const pane = (id: ChatPane) => () => useSidePanel.getState().toggle(id);
  useShortcutHandler(chatToolInfo.changes.command, pane("changes"), visible);
  useShortcutHandler(chatToolInfo.browser.command, pane("browser"), visible);
  useShortcutHandler(chatToolInfo.files.command, pane("files"), visible);
  useShortcutHandler(chatToolInfo.terminal.command, pane("terminal"), visible);
  useShortcutHandler(chatToolInfo.ports.command, pane("ports"), visible);
  useShortcutHandler(chatToolInfo.tasks.command, pane("tasks"), visible);
  useShortcutHandler(chatToolInfo.memory.command, openMemory, visible);
}

/**
 * Opens the Browser pane for the browser log, and when an agent starts on a page. While the pane is shut, an agent at
 * work decides what it opens on: its page, or else the person's own tabs. Otherwise only the person switches it.
 */
export function useBrowserPaneSync(conversationId: string, active: boolean) {
  const chat = chatKey(conversationId);
  const logOpen = useBrowserLog((state) => Boolean(state.chats[chat]));
  const paneOpen = useSidePanel((state) => state.panes.includes("browser"));
  const working = useAgentBrowser((state) =>
    Boolean(
      state.chats[chat]?.views.some((view) => view.status === "working" && view.tabs.length > 0),
    ),
  );
  useEffect(() => {
    if (active && logOpen) useSidePanel.getState().open("browser");
  }, [active, chat, logOpen]);
  useEffect(() => {
    if (active && !paneOpen) setBrowserExpanded(chat, working);
  }, [active, chat, paneOpen, working]);
  // An agent that starts on a page shows it. What the person looks at after that is theirs to choose.
  const before = useRef({ chat, working });
  useEffect(() => {
    const started = working && before.current.chat === chat && !before.current.working;
    before.current = { chat, working };
    if (!active || !started) return;
    setBrowserExpanded(chat, true);
    useSidePanel.getState().open("browser");
  }, [active, chat, working]);
}

export function useHelperPane(conversationId: string, active: boolean, frame?: string) {
  const open = useOpenHelper((state) => state.open);
  useEffect(() => {
    if (!active || !open || open.conversationId !== conversationId || open.frame !== frame) return;
    useSidePanel.getState().open("tasks", !!useOpenHelper.getState().alternate);
  }, [active, open, conversationId, frame]);
}
