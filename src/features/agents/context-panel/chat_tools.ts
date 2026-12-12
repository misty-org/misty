import type { LucideIcon } from "lucide-react";
import { chatToolIcons } from "@misty/ui";
import type { ChatPane, ChatTool } from "./side_panel_store";

export const chatToolInfo: Record<ChatTool, { name: string; icon: LucideIcon; command: string }> = {
  activity: { name: "Activity", icon: chatToolIcons.activity, command: "chat.activity" },
  changes: { name: "Changes", icon: chatToolIcons.changes, command: "chat.changes" },
  browser: { name: "Browser", icon: chatToolIcons.browser, command: "chat.browser" },
  files: { name: "Files", icon: chatToolIcons.files, command: "chat.files" },
  terminal: { name: "Terminal", icon: chatToolIcons.terminal, command: "chat.terminal" },
  sideChat: { name: "Side chat", icon: chatToolIcons.sideChat, command: "chat.side_chat" },
  tasks: { name: "Background tasks", icon: chatToolIcons.tasks, command: "chat.background_tasks" },
};

export const paneOrder: ChatPane[] = [
  "changes",
  "browser",
  "files",
  "terminal",
  "sideChat",
  "tasks",
];
