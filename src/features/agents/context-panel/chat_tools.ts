import { CalendarClock, Plug, Smartphone, type LucideIcon } from "lucide-react";
import { chatToolIcons } from "@misty/ui";
import type { ChatPane, ChatTool } from "./side_panel_store";

export const chatToolInfo: Record<ChatTool, { name: string; icon: LucideIcon; command: string }> = {
  activity: { name: "Overview", icon: chatToolIcons.activity, command: "chat.activity" },
  changes: { name: "Changes", icon: chatToolIcons.changes, command: "chat.changes" },
  browser: { name: "Browser", icon: chatToolIcons.browser, command: "chat.browser" },
  files: { name: "Files", icon: chatToolIcons.files, command: "chat.files" },
  terminal: { name: "Terminal", icon: chatToolIcons.terminal, command: "chat.terminal" },
  simulator: { name: "Simulator", icon: Smartphone, command: "workspace.show_simulator" },
  sideChat: { name: "Side chat", icon: chatToolIcons.sideChat, command: "chat.side_chat" },
  tasks: { name: "Background tasks", icon: chatToolIcons.tasks, command: "chat.background_tasks" },
  automations: { name: "Automations", icon: CalendarClock, command: "" },
  plugins: { name: "Plugin Panels", icon: Plug, command: "" },
};

export const paneOrder: ChatPane[] = [
  "changes",
  "browser",
  "files",
  "terminal",
  "simulator",
  "sideChat",
  "tasks",
  "automations",
  "plugins",
];
