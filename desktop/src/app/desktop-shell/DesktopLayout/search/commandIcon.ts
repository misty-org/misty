import {
  Columns2,
  Folder,
  Galaxy,
  Globe,
  Keyboard,
  ListTodo,
  MessageSquare,
  PanelLeft,
  Pin,
  Plus,
  RefreshCw,
  Settings,
  Terminal,
  TerminalSquare,
  type LucideIcon,
} from "lucide-react";

export function commandIcon(command: { id: string }, isPinned: boolean): LucideIcon {
  if (isPinned) return Pin;
  const id = command.id.toLowerCase();
  if (id.includes("split") || id.includes("pane")) return Columns2;
  if (id.includes("sidebar")) return PanelLeft;
  if (id.includes("terminal") || id.includes("shell")) return Terminal;
  if (id.includes("settings")) return Settings;
  if (id.includes("space")) return Galaxy;
  if (id.includes("task")) return ListTodo;
  if (id.includes("file") || id.includes("explorer") || id.includes("folder")) return Folder;
  if (id.includes("browser")) return Globe;
  if (id.includes("refresh") || id.includes("reload")) return RefreshCw;
  if (id.includes("new_tab") || id.includes("new")) return Plus;
  if (id.includes("shortcut") || id.includes("key")) return Keyboard;
  if (id.includes("chat") || id.includes("thread")) return MessageSquare;
  return TerminalSquare;
}
