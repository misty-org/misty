// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import {
  canInvokeShortcutCommand,
  invokeShortcutCommand,
  shortcutCommandRegistry,
  shortcutSearchTerms,
} from "@/features/shortcuts";
import { commandRegistry } from "./command_registry";

const hidden = new Set(["app.command_palette", "workspace.show_commands"]);

export function registerBuiltinCommands() {
  for (const definition of shortcutCommandRegistry) {
    if (hidden.has(definition.id)) continue;
    commandRegistry.register({
      id: `shortcut:${definition.id}`,
      title: () => definition.label,
      keywords: () => [
        definition.id,
        definition.category,
        ...definition.aliases,
        ...shortcutSearchTerms(definition.id),
      ],
      shortcutId: definition.id,
      available: () => canInvokeShortcutCommand(definition.id),
      run: () => requestAnimationFrame(() => void invokeShortcutCommand(definition.id, "palette")),
    });
  }
}
