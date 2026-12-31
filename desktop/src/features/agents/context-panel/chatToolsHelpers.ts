import {
  GitPullRequest,
  Monitor,
  Network,
  Server,
  Smartphone,
  type LucideIcon,
} from "lucide-react";
import { chatToolIcons } from "@misty-ui/desktop";
import type { ChatPane, ChatTool } from "./sidePanelStore";

export const chatToolInfo: Record<ChatTool, { name: string; icon: LucideIcon; command: string }> = {
  activity: { name: "Overview", icon: chatToolIcons.activity, command: "chat.activity" },
  changes: { name: "Changes", icon: chatToolIcons.changes, command: "chat.changes" },
  prs: { name: "Pull requests", icon: GitPullRequest, command: "chat.prs" },
  browser: { name: "Browser", icon: chatToolIcons.browser, command: "chat.browser" },
  files: { name: "Files", icon: chatToolIcons.files, command: "chat.files" },
  terminal: { name: "Terminal", icon: chatToolIcons.terminal, command: "chat.terminal" },
  ports: { name: "Ports", icon: Server, command: "chat.ports" },
  machine: { name: "Machine", icon: Monitor, command: "chat.machine" },
  swarm: { name: "Swarm", icon: Network, command: "chat.swarm" },
  simulator: { name: "Simulator", icon: Smartphone, command: "workspace.show_simulator" },
  tasks: { name: "Background tasks", icon: chatToolIcons.tasks, command: "chat.background_tasks" },
  memory: { name: "Memory", icon: chatToolIcons.memory, command: "chat.memory" },
};

export const paneOrder: ChatPane[] = [
  "changes",
  "prs",
  "browser",
  "files",
  "terminal",
  "ports",
  "machine",
  "swarm",
  "simulator",
  "tasks",
];
