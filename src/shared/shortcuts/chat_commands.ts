import { command } from "./factory";

export const chatCommands = [
  command("app.command_palette", "Search", {
    description: "Open anything in Misty, find it, or type an address.",
    category: "Misty",
    aliases: ["commands", "palette", "run command", "find", "search", "apps", "launcher"],
    mac: null,
    windows: null,
    allowInEditable: true,
    allowShadowing: true,
  }),
  command("chat.search", "Search in chat", {
    description: "Find text in this chat, with next and previous.",
    category: "Chat",
    scope: "workspace",
    aliases: ["find", "search messages"],
    mac: "Cmd+F",
    windows: "Ctrl+F",
    allowInEditable: true,
    allowShadowing: true,
  }),
  command("chat.focus_composer", "Focus message box", {
    description: "Put the cursor in this chat's message box.",
    category: "Chat",
    scope: "workspace",
    aliases: ["compose", "type a message"],
    mac: "Cmd+L",
    windows: "Ctrl+L",
    allowInEditable: true,
    allowShadowing: true,
  }),
  command("chat.stop_run", "Stop the reply", {
    description: "Stop the run answering in this chat.",
    category: "Chat",
    scope: "workspace",
    aliases: ["cancel", "interrupt"],
    allowInEditable: true,
  }),
];
