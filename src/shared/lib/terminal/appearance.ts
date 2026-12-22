// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import type { ITheme } from "@xterm/xterm";
import { terminalPaletteKeys, terminalColorTokens } from "@misty/ui";

export const TERMINAL_FONT_SIZE = 12.5;
export const DEFAULT_MONO_STACK =
  'ui-monospace, "SF Mono", SFMono-Regular, Menlo, Consolas, monospace';

export function computedMonoFontStack(): string {
  if (typeof window === "undefined" || typeof document === "undefined") return "";
  try {
    return getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim();
  } catch {
    return "";
  }
}

export function terminalFontFamily(): string {
  return computedMonoFontStack() || DEFAULT_MONO_STACK;
}

function xtermColor(value: string): string | undefined {
  const color = value.trim();
  return /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(color) || /^rgba?\(/i.test(color)
    ? color
    : undefined;
}

function themeVariable(name: string): string | undefined {
  try {
    return xtermColor(getComputedStyle(document.documentElement).getPropertyValue(name));
  } catch {
    return undefined;
  }
}

export function terminalTheme(on: "card" | "panel" | "terminal" = "card"): ITheme {
  const result = defaultTheme(on === "terminal" ? "panel" : on);
  if (on === "terminal") result.background = themeVariable("--misty-theme-bg") ?? result.background;
  const computed = getComputedStyle(document.documentElement);
  for (const [slot, token] of Object.entries(terminalColorTokens)) {
    const value = xtermColor(computed.getPropertyValue(token));
    if (value) result[slot as keyof typeof terminalColorTokens] = value;
  }
  const style = document.documentElement.style;
  for (const key of terminalPaletteKeys) {
    const value = xtermColor(style.getPropertyValue(`--misty-terminal-${key}`));
    if (value) result[key] = value;
  }
  return result;
}

function defaultTheme(on: "card" | "panel"): ITheme {
  const root = document.documentElement;
  const dark = root.dataset.theme ? root.dataset.theme === "dark" : root.classList.contains("dark");
  const background =
    (on === "panel" ? themeVariable("--misty-theme-sidebar") : undefined) ??
    themeVariable("--misty-theme-card") ??
    (dark ? "#191919" : "#ffffff");
  const foreground = themeVariable("--misty-theme-text") ?? (dark ? "#e0e0e0" : "#1f2328");
  if (dark) {
    return {
      background,
      foreground,
      cursor: foreground,
      selectionBackground: "rgba(255, 255, 255, 0.22)",
      black: "#000000",
      red: "#cd3131",
      green: "#0dbc79",
      yellow: "#e5e510",
      blue: "#2472c8",
      magenta: "#bc3fbc",
      cyan: "#11a8cd",
      white: "#e5e5e5",
      brightBlack: "#666666",
      brightRed: "#f14c4c",
      brightGreen: "#23d18b",
      brightYellow: "#f5f543",
      brightBlue: "#3b8eea",
      brightMagenta: "#d670d6",
      brightCyan: "#29b8db",
      brightWhite: "#ffffff",
    };
  }
  return {
    background,
    foreground,
    cursor: foreground,
    selectionBackground: "rgba(0, 0, 0, 0.16)",
    black: "#000000",
    red: "#cd3131",
    green: "#00bc00",
    yellow: "#9a6700",
    blue: "#0451a5",
    magenta: "#bc05bc",
    cyan: "#0598bc",
    white: "#555555",
    brightBlack: "#666666",
    brightRed: "#cd3131",
    brightGreen: "#14ce14",
    brightYellow: "#7d5500",
    brightBlue: "#0451a5",
    brightMagenta: "#bc05bc",
    brightCyan: "#0598bc",
    brightWhite: "#a5a5a5",
  };
}
