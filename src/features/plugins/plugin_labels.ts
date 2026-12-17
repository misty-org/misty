import type { PluginCardEntry } from "@misty/ui";
import type { Installation } from "./library";
import type { Release } from "./manifest";

export function label(kind: string): string {
  switch (kind) {
    case "commands":
      return "Commands";
    case "keybindings":
      return "Shortcuts";
    case "statusBarItems":
      return "Status bar";
    case "iconThemes":
      return "File icons";
    case "syntaxes":
      return "Editor languages";
    case "mcpServers":
      return "MCP servers";
    case "fonts":
      return "Fonts";
    case "languagePacks":
      return "Languages";
    case "settings":
      return "Settings";
    case "skills":
      return "Skills";
    case "panels":
      return "Panels";
    case "customEditors":
      return "Custom editors";
    case "tools":
      return "Agent tools";
    case "events":
      return "Events";
    case "hooks":
      return "Hooks";
    case "connectors":
      return "Connectors";
    case "vmRecipes":
      return "Env recipes";
    case "pageScripts":
      return "Page scripts";
    case "browserActions":
      return "Browser actions";
    default:
      return kind.replace(/([A-Z])/g, " $1").toLowerCase();
  }
}

export function card(release: Release, current?: Installation): PluginCardEntry {
  const { manifest: m } = release;
  return {
    id: release.key,
    name: m.name,
    description: m.description,
    version: m.version,
    source:
      release.source === "bundled"
        ? "Misty"
        : release.source === "catalog"
          ? "Orca catalog"
          : "Local file",
    enabled: current?.enabled,
    update: !!current && current.release.identity !== release.identity,
    tags: [...new Set(release.contributions.map((c) => label(c.kind)))],
  };
}

export function contributionDetails(release: Release) {
  const { manifest: m } = release;
  return release.contributions
    .map((item, i) => {
      const command =
        item.kind === "commands"
          ? m.contributes.commands[i - m.contributes.panels.length]
          : undefined;
      return {
        label: item.name,
        detail: [label(item.kind), command?.action ?? item.detail].filter(Boolean).join(" / "),
      };
    })
    .filter((_, i) => release.contributions[i].kind !== "mcpServers");
}
