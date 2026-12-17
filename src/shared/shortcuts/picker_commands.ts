// Defaults from T3 Code packages/shared/src/keybindings.ts (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { command } from "./factory";
import type { ShortcutCommandDefinition } from "./shortcut_types";

export const modelSlots = Array.from({ length: 9 }, (_, index) => index + 1);
export const usageMetrics = [
  ["cost", "Cost", "C"],
  ["tokens", "Tokens", "T"],
  ["limits", "Limits", "L"],
] as const;
export const usagePeriods = [
  ["day", 1],
  ["week", 7],
  ["month", 30],
  ["quarter", 90],
] as const;

export const pickerCommands: ShortcutCommandDefinition[] = [
  ...modelSlots.map((n) =>
    command("modelPicker.jump." + n, "Select visible model " + n, {
      category: "Model picker",
      description: "Choose model " + n + " in the filtered list while the model picker is open.",
      scope: "tool:model-picker",
      allowShadowing: true,
      allowInEditable: true,
      mac: "Cmd+" + n,
      windows: "Ctrl+" + n,
    }),
  ),
  command("usage.open", "Toggle usage dashboard", {
    category: "Usage",
    description: "Review local usage, cost and CLI limits.",
    scope: "workspace",
    mac: "Cmd+U",
    windows: "Ctrl+U",
  }),
  ...usageMetrics.map(([value, label, key]) =>
    command("usage." + value, "Show usage by " + label.toLowerCase(), {
      category: "Usage",
      description: "Select " + label + " in the open usage dashboard.",
      scope: "tool:usage",
      mac: key,
      allowShadowing: true,
    }),
  ),
  ...usagePeriods.map(([value, days], i) =>
    command(
      "usage.period." + value,
      "Show " + (days === 1 ? "24 hours" : days + " days") + " of usage",
      {
        category: "Usage",
        description: "Change the period for token and cost history.",
        scope: "tool:usage",
        allowShadowing: true,
        mac: (i < 2 ? "Cmd+Shift+" : "Cmd+Option+") + (i + 1),
        windows: "Ctrl+Shift+" + (i + 1),
      },
    ),
  ),
].map((definition) => ({ ...definition, desktopOnly: true }));
