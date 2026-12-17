import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

// The terminal is a separate Rust binary. Keep its source buildable without
// Node, while checking its built-in colors against the same UI package as Vite.
const colors = new URL("../node_modules/@misty/ui/styles/theme.css", import.meta.url);
export const paletteFile = new URL(
  "../packages/terminal-tui/src/app/misty_palette.rs",
  import.meta.url,
);

const roles = {
  accent: "misty-theme-text-bright",
  panel_bg: "misty-theme-bg",
  active_row_bg: "misty-theme-hover",
  selection_bg: "misty-theme-active",
  surface0: "misty-theme-border-strong",
  surface1: "misty-theme-active",
  surface_dim: "misty-theme-border",
  overlay0: "misty-theme-text-muted",
  overlay1: "workspace-tab-muted",
  text: "misty-theme-text",
  subtext0: "workspace-tab-text",
  mauve: "tone-group-purple",
  green: "tone-group-green",
  yellow: "tone-group-yellow",
  red: "misty-theme-danger",
  blue: "tone-group-blue",
  teal: "tone-group-cyan",
  peach: "tone-group-orange",
} as const;

export function renderTerminalPalette(css = readFileSync(colors, "utf8")) {
  const lines = [
    "// Generated from @misty/ui/styles/theme.css by node tasks/terminal_theme.ts.",
    "// Leave sidebar_bg reset so xterm supplies the active Misty surface.",
    "use super::state::Palette;",
    "use ratatui::style::Color;",
  ];
  for (const [name, selector] of [
    ["dark", ":root"],
    ["light", ':root[data-theme="light"]'],
  ]) {
    const block = css.split(selector + " {")[1]?.split("}")[0] ?? "";
    lines.push(
      "",
      `pub(super) fn ${name}() -> Palette {`,
      "    Palette {",
      "        accent_fg: None,",
      "        sidebar_bg: Color::Reset,",
    );
    for (const [field, token] of Object.entries(roles)) {
      const hex = new RegExp(`--${token}:\\s*#([0-9a-f]{6});`, "i").exec(block)?.[1];
      if (!hex) throw new Error(`Missing ${name} color --${token} in @misty/ui`);
      const rgb = hex
        .match(/../g)!
        .map((pair) => Number.parseInt(pair, 16))
        .join(", ");
      lines.push(`        ${field}: Color::Rgb(${rgb}),`);
    }
    lines.push("    }", "}");
  }
  return lines.join("\n") + "\n";
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  writeFileSync(paletteFile, renderTerminalPalette());
}
