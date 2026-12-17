import { useEffect, useRef, type RefObject } from "react";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import {
  closeAgentBrowser,
  isBrowserOpen,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agent_browser_store";
import { notify } from "@misty/ui";
import { openBlankBrowserTab, openChatBrowser } from "@/features/agents/tabs/agent_person_tabs";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { closeBrowserLog, useBrowserLog } from "@/features/agents/browser-log/browser_log_store";
import { useSideThread } from "@/features/agents/conversations/view/side_thread";
import { usePanelShortcuts } from "./use_panel_shortcuts";
import { chatToolInfo } from "./chat_tools";
import { useSidePanel, type ChatPane, type ChatTool } from "./side_panel_store";

export function useToolShortcuts(): Record<ChatTool | "toolkit", string> {
  return {
    toolkit: useShortcutLabel("rightPanel.toggle"),
    activity: useShortcutLabel(chatToolInfo.activity.command),
    changes: useShortcutLabel(chatToolInfo.changes.command),
    browser: useShortcutLabel(chatToolInfo.browser.command),
    files: useShortcutLabel(chatToolInfo.files.command),
    terminal: useShortcutLabel(chatToolInfo.terminal.command),
    sideChat: useShortcutLabel(chatToolInfo.sideChat.command),
    tasks: useShortcutLabel(chatToolInfo.tasks.command),
  };
}

export function openRightBrowser(conversationId: string) {
  const chat = chatKey(conversationId);
  if (!openBlankBrowserTab(chat)) {
    notify({ message: "Close one browser view before opening another.", tone: "error" });
    return;
  }
  closeBrowserLog(chat);
  const panel = useSidePanel.getState();
  panel.open("browser");
  if (useSidePanel.getState().widened) panel.toggleWidened();
}

export function useChatToolShortcuts(
  shown: RefObject<HTMLElement | null>,
  active: boolean,
  conversationId?: string,
) {
  usePanelShortcuts(
    shown,
    active,
    conversationId === undefined ? undefined : () => openRightBrowser(conversationId),
  );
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
  useShortcutHandler(chatToolInfo.sideChat.command, pane("sideChat"), visible);
  useShortcutHandler(chatToolInfo.tasks.command, pane("tasks"), visible);
}

export function useBrowserPaneSync(conversationId: string, active: boolean) {
  const chat = chatKey(conversationId);
  const agentOpened = useAgentBrowser((state) => isBrowserOpen(state.chats[chat]));
  const detached = useAgentBrowser((state) => Boolean(state.chats[chat]?.detached));
  const logOpen = useBrowserLog((state) => Boolean(state.chats[chat]));
  const paneOpen = useSidePanel((state) => state.panes.includes("browser"));
  const was = useRef({ chat, agentOpened, logOpen, paneOpen });
  useEffect(() => {
    const before = was.current;
    was.current = { chat, agentOpened, logOpen, paneOpen };
    if (!active) return;
    if ((agentOpened && !before.agentOpened) || (logOpen && !before.logOpen)) {
      useSidePanel.getState().open("browser");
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

export function useSideThreadPanes(conversationId: string, active: boolean, frame?: string) {
  const open = useSideThread((state) => state.open);
  useEffect(() => {
    if (!active || !open || open.conversationId !== conversationId) return;
    if (open.kind === "helper" && open.frame !== frame) return;
    if (open.kind === "thread" && open.frame && open.frame !== frame) return;
    const alternate = useSideThread.getState().alternate;
    useSidePanel
      .getState()
      .open(
        open.kind === "helper" ? "tasks" : "sideChat",
        open.kind === "thread" && !open.frame ? undefined : !!alternate,
      );
  }, [active, open, conversationId, frame]);
}
