import { readIcons } from "./icon_themes";
import type { PluginManifest } from "@plugin-protocol/plugins/manifest/plugin-manifest";
import { parsePluginAppThemeArtifact } from "@plugin-protocol/plugins/artifacts/plugin-theme-artifact";
import { parsePluginTerminalThemeArtifact } from "@plugin-protocol/plugins/artifacts/plugin-terminal-theme-artifact";
import {
  safePluginThemeTokens,
  browserColorProbe,
  type ColorProbe,
} from "@plugin-protocol/appearance/plugin-theme-tokens";
import { contrastRatio, hexToRgb } from "@plugin-protocol/color/rgba-contrast";

export type ThemeKind = "app" | "terminal" | "icons";
export type Palette = {
  id: string;
  title: string;
  kind: ThemeKind;
  mode: string;
  colors: Record<string, string>;
  icons?: ReturnType<typeof readIcons>;
};
export type ThemeFiles = Record<string, string>;
export const themeLimit = 16 * 1024;
const probe: ColorProbe = (value) =>
  /^#(?:[a-f\d]{3}|[a-f\d]{6})$/i.test(value)
    ? hexToRgb(value)
    : typeof CSS !== "undefined" && typeof CSS.supports === "function"
      ? browserColorProbe(value)
      : null;

export function readThemes(m: PluginManifest, files: ThemeFiles) {
  const palettes: Palette[] = [];
  const issues: string[] = [];
  const warnings: string[] = [];
  const assets: ThemeFiles = Object.create(null);
  const read = (path: string) => {
    const text = Object.hasOwn(files, path) ? files[path] : undefined;
    if (typeof text !== "string")
      throw new Error("Import the plugin folder to include its theme files.");
    if (new TextEncoder().encode(text).length > themeLimit)
      throw new Error("This theme exceeds 16 KB.");
    assets[path] = text;
    return text;
  };
  for (const kind of ["app", "terminal"] as const) {
    const items = kind === "app" ? m.contributes.themes : m.contributes.terminalThemes;
    for (const { id, title, path } of items) {
      try {
        if (kind === "app") {
          const theme = parsePluginAppThemeArtifact(read(path), "strict");
          const colors = safePluginThemeTokens(theme.tokens, theme.base, {}, probe);
          if (!colors["--foreground"] || !colors["--background"])
            throw new Error(
              "The text and background need more contrast or a supported color format.",
            );
          if (theme.background || theme.tokenColors)
            warnings.push(
              `${title} includes media or syntax rules. Only the interface colors will apply.`,
            );
          palettes.push({ kind, id, title, mode: theme.base, colors });
        } else {
          const { mode, terminal } = parsePluginTerminalThemeArtifact(read(path), "strict");
          if (contrastRatio(hexToRgb(terminal.foreground!), hexToRgb(terminal.background!)) < 4.5)
            throw new Error("The terminal needs more contrast.");
          palettes.push({ kind, id, title, mode, colors: { ...terminal } });
        }
      } catch (error) {
        issues.push(`${title} — ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  }
  for (const { id, title, path } of m.contributes.iconThemes) {
    try {
      palettes.push({
        id,
        title,
        kind: "icons",
        mode: "unknown",
        colors: {},
        icons: readIcons(path, files, assets),
      });
    } catch (error) {
      issues.push(title + " — " + (error instanceof Error ? error.message : "Invalid icon theme."));
    }
  }
  return { palettes, issues, warnings, assets };
}
