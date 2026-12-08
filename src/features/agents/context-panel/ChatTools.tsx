import { useEffect, useRef, type RefObject } from "react";
import { Toolkit } from "@misty/ui";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import {
  closeAgentBrowser,
  isBrowserOpen,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agent_browser_store";
import { toggleChatBrowser } from "@/features/agents/tabs/agent_person_tabs";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { useBrowserLog } from "@/features/agents/browser-log/browser_log_store";
import { useSideThread } from "@/features/agents/conversations/view/side_thread";
import { chatToolInfo, paneOrder } from "./chat_tools";
import {
  sidePanelShown,
  useSidePanel,
  type ChatPane,
  type ChatTool,
} from "./side_panel_store";

export function useToolShortcuts(): Record<ChatTool, string> {
  return {
    activity: useShortcutLabel(chatToolInfo.activity.command),
    changes: useShortcutLabel(chatToolInfo.changes.command),
    browser: useShortcutLabel(chatToolInfo.browser.command),
    files: useShortcutLabel(chatToolInfo.files.command),
    terminal: useShortcutLabel(chatToolInfo.terminal.command),
    sideChat: useShortcutLabel(chatToolInfo.sideChat.command),
    tasks: useShortcutLabel(chatToolInfo.tasks.command),
  };
}

export function ChatToolkit() {
  const shortcuts = useToolShortcuts();
  const open = useSidePanel((state) => (sidePanelShown(state) ? state.active : null));
  return (
    <Toolkit
      label="Tools"
      tools={paneOrder.map((pane) => ({
        id: pane,
        label: chatToolInfo[pane].name,
        icon: chatToolInfo[pane].icon,
        shortcut: shortcuts[pane] || undefined,
        pressed: open === pane,
        onSelect: () => useSidePanel.getState().toggle(pane),
      }))}
    />
  );
}

export function useChatToolShortcuts(shown: RefObject<HTMLElement | null>, active: boolean) {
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
  const logOpen = useBrowserLog((state) => Boolean(state.chats[chat]));
  const paneOpen = useSidePanel((state) => state.panes.includes("browser"));
  const was = useRef({ agentOpened, logOpen, paneOpen });
  useEffect(() => {
    const before = was.current;
    was.current = { agentOpened, logOpen, paneOpen };
    if (!active) return;
    if ((agentOpened && !before.agentOpened) || (logOpen && !before.logOpen)) {
      useSidePanel.getState().open("browser");
      return;
    }
    if (paneOpen && !before.paneOpen && !agentOpened) toggleChatBrowser(chat);
    if (!paneOpen && before.paneOpen && agentOpened) closeAgentBrowser(chat);
  }, [active, chat, agentOpened, logOpen, paneOpen]);
}

export function useSideThreadPanes(conversationId: string, active: boolean) {
  const open = useSideThread((state) => state.open);
  useEffect(() => {
    if (!active || !open || open.conversationId !== conversationId) return;
    useSidePanel.getState().open(open.kind === "helper" ? "tasks" : "sideChat");
  }, [active, open, conversationId]);
}
