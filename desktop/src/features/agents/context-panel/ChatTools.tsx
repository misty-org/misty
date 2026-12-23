import { useContext, useEffect, useRef, type RefObject } from "react";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import {
  closeAgentBrowser,
  isBrowserOpen,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agent_browser_store";
import { openChatBrowser } from "@/features/agents/tabs/agent_person_tabs";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { useBrowserLog } from "@/features/agents/browser-log/browser_log_store";
import { useOpenHelper } from "@/features/agents/conversations/view/open_helper";
import { usePanelShortcuts } from "./use_panel_shortcuts";
import { chatToolInfo } from "./chat_tools";
import { useSidePanel, type ChatPane, type ChatTool } from "./side_panel_store";
import { ToolHostContext } from "@/features/agents/tool_host";

export function useToolShortcuts(): Record<ChatTool | "toolkit", string> {
  return {
    toolkit: useShortcutLabel("rightPanel.toggle"),
    activity: useShortcutLabel(chatToolInfo.activity.command),
    changes: useShortcutLabel(chatToolInfo.changes.command),
    browser: useShortcutLabel(chatToolInfo.browser.command),
    files: useShortcutLabel(chatToolInfo.files.command),
    terminal: useShortcutLabel(chatToolInfo.terminal.command),
    tasks: useShortcutLabel(chatToolInfo.tasks.command),
    simulator: useShortcutLabel(chatToolInfo.simulator.command),
  };
}

export function useChatToolShortcuts(
  shown: RefObject<HTMLElement | null>,
  active: boolean,
  toggleTasks: () => void = () => useSidePanel.getState().toggle("tasks"),
) {
  // A page with its own blocks answers for those tools, and its chat has no side panel.
  const host = useContext(ToolHostContext);
  usePanelShortcuts(shown, active && !host);
  const visible = () =>
    active && Boolean(shown.current?.isConnected && shown.current.getClientRects().length);
  useShortcutHandler(
    chatToolInfo.activity.command,
    () => useSidePanel.getState().toggleActivity(),
    visible,
  );
  const pane = (id: ChatPane) => () => useSidePanel.getState().toggle(id);
  const drawn = (id: ChatPane) => () => !host?.panes.has(id) && visible();
  useShortcutHandler(chatToolInfo.changes.command, pane("changes"), drawn("changes"));
  useShortcutHandler(chatToolInfo.browser.command, pane("browser"), drawn("browser"));
  useShortcutHandler(chatToolInfo.files.command, pane("files"), drawn("files"));
  useShortcutHandler(chatToolInfo.terminal.command, pane("terminal"), drawn("terminal"));
  useShortcutHandler(chatToolInfo.tasks.command, toggleTasks, visible);
}

/**
 * Keeps the chat's browser and the place that shows it together: the side panel, or `own` for a
 * page with its own Browser.
 */
export function useBrowserPaneSync(
  conversationId: string,
  active: boolean,
  own?: { open: boolean; show(): void },
) {
  const chat = chatKey(conversationId);
  const agentOpened = useAgentBrowser((state) => isBrowserOpen(state.chats[chat]));
  const detached = useAgentBrowser((state) => Boolean(state.chats[chat]?.detached));
  const logOpen = useBrowserLog((state) => Boolean(state.chats[chat]));
  const inPanel = useSidePanel((state) => state.panes.includes("browser"));
  const paneOpen = own ? own.open : inPanel;
  const show = useRef(own?.show);
  useEffect(() => {
    show.current = own?.show;
  });
  const was = useRef({ chat, agentOpened, logOpen, paneOpen });
  useEffect(() => {
    const before = was.current;
    was.current = { chat, agentOpened, logOpen, paneOpen };
    if (!active) return;
    if ((agentOpened && !before.agentOpened) || (logOpen && !before.logOpen)) {
      if (show.current) show.current();
      else useSidePanel.getState().open("browser");
      return;
    }
    if (paneOpen && !agentOpened && !detached) {
      openChatBrowser(chat);
      return;
    }
    if (!paneOpen && before.paneOpen && before.chat === chat && agentOpened)
      closeAgentBrowser(chat);
  }, [active, chat, agentOpened, detached, logOpen, paneOpen]);
}

export function useHelperPane(
  conversationId: string,
  active: boolean,
  frame?: string,
  showTasks?: () => void,
) {
  const open = useOpenHelper((state) => state.open);
  useEffect(() => {
    if (!active || !open || open.conversationId !== conversationId || open.frame !== frame) return;
    if (showTasks) showTasks();
    else useSidePanel.getState().open("tasks", !!useOpenHelper.getState().alternate);
  }, [active, open, conversationId, frame, showTasks]);
}
