export const appThemeChangedEvent = "misty://app-theme-changed";

export interface NamedThemeDefinition {
  id: string;
  name: string;
  mode: "dark" | "light";
  builtIn?: boolean;
  source?: string;
  colors: {
    canvas: string;
    surface: string;
    foreground: string;
    muted: string;
    accent: string;
    border: string;
  };
}

export const BUILTIN_THEMES: readonly NamedThemeDefinition[] = [
  {
    id: "misty-dark",
    name: "Misty Default Dark",
    mode: "dark",
    builtIn: true,
    colors: { canvas: "", surface: "", foreground: "", muted: "", accent: "", border: "" },
  },
  {
    id: "misty-light",
    name: "Misty Default Light",
    mode: "light",
    builtIn: true,
    colors: { canvas: "", surface: "", foreground: "", muted: "", accent: "", border: "" },
  },
  {
    id: "dracula",
    name: "Dracula",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#282a36",
      surface: "#21222c",
      foreground: "#f8f8f2",
      muted: "#6272a4",
      accent: "#bd93f9",
      border: "#44475a",
    },
  },
  {
    id: "catppuccin-mocha",
    name: "Catppuccin Mocha",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#1e1e2e",
      surface: "#181825",
      foreground: "#cdd6f4",
      muted: "#a6adc8",
      accent: "#89b4fa",
      border: "#313244",
    },
  },
  {
    id: "catppuccin-latte",
    name: "Catppuccin Latte",
    mode: "light",
    builtIn: true,
    colors: {
      canvas: "#eff1f5",
      surface: "#e6e9ef",
      foreground: "#4c4f69",
      muted: "#6c6f85",
      accent: "#1e66f5",
      border: "#ccd0da",
    },
  },
  {
    id: "nord",
    name: "Nord",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#2e3440",
      surface: "#272c36",
      foreground: "#eceff4",
      muted: "#d8dee9",
      accent: "#88c0d0",
      border: "#3b4252",
    },
  },
  {
    id: "tokyo-night",
    name: "Tokyo Night",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#1a1b26",
      surface: "#16161e",
      foreground: "#c0caf5",
      muted: "#7aa2f7",
      accent: "#bb9af7",
      border: "#292e42",
    },
  },
  {
    id: "one-dark-pro",
    name: "One Dark Pro",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#282c34",
      surface: "#21252b",
      foreground: "#abb2bf",
      muted: "#7f848e",
      accent: "#61afef",
      border: "#3e4451",
    },
  },
  {
    id: "gruvbox-dark",
    name: "Gruvbox Dark",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#282828",
      surface: "#1d2021",
      foreground: "#ebdbb2",
      muted: "#a89984",
      accent: "#fe8019",
      border: "#3c3836",
    },
  },
  {
    id: "gruvbox-light",
    name: "Gruvbox Light",
    mode: "light",
    builtIn: true,
    colors: {
      canvas: "#fbf1c7",
      surface: "#f2e5bc",
      foreground: "#3c3836",
      muted: "#665c54",
      accent: "#d65d0e",
      border: "#d5c4a1",
    },
  },
  {
    id: "solarized-dark",
    name: "Solarized Dark",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#002b36",
      surface: "#073642",
      foreground: "#93a1a1",
      muted: "#657b83",
      accent: "#268bd2",
      border: "#0d4a5a",
    },
  },
  {
    id: "solarized-light",
    name: "Solarized Light",
    mode: "light",
    builtIn: true,
    colors: {
      canvas: "#fdf6e3",
      surface: "#eee8d5",
      foreground: "#586e75",
      muted: "#839496",
      accent: "#268bd2",
      border: "#dfd8c3",
    },
  },
  {
    id: "rose-pine",
    name: "Rosé Pine",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#191724",
      surface: "#1f1d2e",
      foreground: "#e0def4",
      muted: "#908caa",
      accent: "#c4a7e7",
      border: "#26233a",
    },
  },
  {
    id: "rose-pine-dawn",
    name: "Rosé Pine Dawn",
    mode: "light",
    builtIn: true,
    colors: {
      canvas: "#faf4ed",
      surface: "#fffaf3",
      foreground: "#575279",
      muted: "#797593",
      accent: "#907aa9",
      border: "#dfdad9",
    },
  },
  {
    id: "github-dark",
    name: "GitHub Dark",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#0d1117",
      surface: "#161b22",
      foreground: "#e6edf3",
      muted: "#8b949e",
      accent: "#58a6ff",
      border: "#30363d",
    },
  },
  {
    id: "github-light",
    name: "GitHub Light",
    mode: "light",
    builtIn: true,
    colors: {
      canvas: "#ffffff",
      surface: "#f6f8fa",
      foreground: "#1f2328",
      muted: "#656d76",
      accent: "#0969da",
      border: "#d0d7de",
    },
  },
  {
    id: "monokai-pro",
    name: "Monokai Pro",
    mode: "dark",
    builtIn: true,
    colors: {
      canvas: "#2d2a2e",
      surface: "#221f22",
      foreground: "#fcfcfa",
      muted: "#939293",
      accent: "#ffd866",
      border: "#403e41",
    },
  },
];

const CUSTOM_THEMES_KEY = "misty.themes.custom.v1";
const THEME_PICKS_KEY = "misty.themes.picks.v1";

export function readCustomThemes(): NamedThemeDefinition[] {
  try {
    const raw = window.localStorage.getItem(CUSTOM_THEMES_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function saveCustomTheme(theme: NamedThemeDefinition): NamedThemeDefinition[] {
  const existing = readCustomThemes().filter((t) => t.id !== theme.id);
  const next = [{ ...theme, builtIn: false }, ...existing];
  try {
    window.localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify(next));
  } catch {}
  return next;
}

export function deleteCustomTheme(id: string): NamedThemeDefinition[] {
  const next = readCustomThemes().filter((t) => t.id !== id);
  try {
    window.localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify(next));
  } catch {}
  return next;
}

export function allThemes(): NamedThemeDefinition[] {
  return [...BUILTIN_THEMES, ...readCustomThemes()];
}

export function readThemePicks(): { dark: string; light: string } {
  try {
    const raw = window.localStorage.getItem(THEME_PICKS_KEY);
    const parsed = raw ? (JSON.parse(raw) as Partial<{ dark: string; light: string }>) : {};
    return {
      dark: parsed.dark || "misty-dark",
      light: parsed.light || "misty-light",
    };
  } catch {
    return { dark: "misty-dark", light: "misty-light" };
  }
}

export function writeThemePicks(picks: { dark: string; light: string }) {
  try {
    window.localStorage.setItem(THEME_PICKS_KEY, JSON.stringify(picks));
  } catch {}
}

const NAMED_THEME_CSS_VARS = [
  "--misty-theme-bg",
  "--misty-theme-workspace",
  "--misty-theme-sidebar",
  "--misty-theme-card",
  "--misty-theme-hover",
  "--misty-theme-active",
  "--misty-theme-text",
  "--misty-theme-text-bright",
  "--misty-theme-text-muted",
  "--misty-theme-border",
  "--misty-theme-border-strong",
  "--workspace-tab-surface",
  "--workspace-tab-surface-top",
  "--workspace-tab-text",
  "--workspace-tab-muted",
  "--misty-accent",
  "--workbench-background",
  "--workbench-surface",
  "--workbench-foreground",
  "--workbench-divider",
] as const;

export function applyNamedThemeForMode(mode: "dark" | "light", options?: { notify?: boolean }) {
  const picks = readThemePicks();
  const id = mode === "light" ? picks.light : picks.dark;
  const theme = allThemes().find((t) => t.id === id);
  const root = document.documentElement;

  for (const key of NAMED_THEME_CSS_VARS) {
    root.style.removeProperty(key);
  }

  if (!theme || theme.id === "misty-dark" || theme.id === "misty-light") {
    delete root.dataset.namedTheme;
    if (options?.notify !== false && typeof window !== "undefined") {
      window.dispatchEvent(new Event(appThemeChangedEvent));
    }
    return;
  }

  const { canvas, surface, foreground, muted, accent, border } = theme.colors;
  const effectiveSurface = surface || canvas;
  const hoverMix =
    effectiveSurface && (accent || foreground)
      ? `color-mix(in srgb, ${accent || foreground} ${mode === "dark" ? "12%" : "9%"}, ${effectiveSurface})`
      : effectiveSurface;
  const activeMix =
    effectiveSurface && (accent || foreground)
      ? `color-mix(in srgb, ${accent || foreground} ${mode === "dark" ? "22%" : "16%"}, ${effectiveSurface})`
      : accent || effectiveSurface;
  const borderStrong =
    border && foreground ? `color-mix(in srgb, ${border} 78%, ${foreground})` : border;

  const mapped: ReadonlyArray<readonly [string, string | undefined]> = [
    ["--misty-theme-bg", canvas],
    ["--misty-theme-workspace", canvas],
    ["--misty-theme-sidebar", effectiveSurface],
    ["--misty-theme-card", effectiveSurface],
    ["--misty-theme-hover", hoverMix],
    ["--misty-theme-active", activeMix],
    ["--misty-theme-text", foreground],
    ["--misty-theme-text-bright", foreground],
    ["--misty-theme-text-muted", muted],
    ["--misty-theme-border", border],
    ["--misty-theme-border-strong", borderStrong],
    ["--workspace-tab-surface", effectiveSurface],
    ["--workspace-tab-surface-top", effectiveSurface],
    ["--workspace-tab-text", foreground],
    ["--workspace-tab-muted", muted],
    ["--misty-accent", accent],
  ];

  root.dataset.namedTheme = theme.id;
  for (const [key, val] of mapped) {
    if (val) root.style.setProperty(key, val);
  }
  if (options?.notify !== false && typeof window !== "undefined") {
    window.dispatchEvent(new Event(appThemeChangedEvent));
  }
}

/** Parses a VS Code color theme JSON object into a Misty NamedThemeDefinition. */
export function parseVsCodeThemeJson(
  rawText: string,
  fallbackName = "Imported Theme",
  source = "VS Code JSON",
): NamedThemeDefinition {
  // Strip single-line // comments and trailing commas commonly found in VS Code JSONC themes.
  const stripped = rawText.replace(/^\s*\/\/.*$/gm, "").replace(/,\s*([}\]])/g, "$1");
  const parsed = JSON.parse(stripped) as {
    name?: string;
    type?: string;
    colors?: Record<string, string>;
  };
  const c = parsed.colors ?? {};
  const mode: "dark" | "light" = parsed.type?.toLowerCase() === "light" ? "light" : "dark";
  const name = (parsed.name || fallbackName).trim();
  const slug =
    name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .slice(0, 32) || "imported";
  return {
    id: `custom-${slug}-${Date.now().toString(36).slice(-4)}`,
    name,
    mode,
    source,
    colors: {
      canvas: c["editor.background"] || (mode === "light" ? "#ffffff" : "#1e1e1e"),
      surface: c["sideBar.background"] || c["panel.background"] || c["editor.background"] || "",
      foreground:
        c["editor.foreground"] || c["foreground"] || (mode === "light" ? "#1f2328" : "#e6edf3"),
      muted: c["descriptionForeground"] || c["sideBarTitle.foreground"] || "",
      accent: c["focusBorder"] || c["button.background"] || c["textLink.foreground"] || "#3b82f6",
      border: c["panel.border"] || c["sideBar.border"] || c["editorGroup.border"] || "",
    },
  };
}

/** Extracts themes from a `.vsix` extension archive (zip). */
export async function importVsixFile(file: File): Promise<NamedThemeDefinition[]> {
  const buf = await file.arrayBuffer();
  const JSZip = (await import("jszip")).default;
  const zip = await JSZip.loadAsync(buf);
  const pkgFile = zip.file("extension/package.json");
  if (!pkgFile) throw new Error("Not a valid .vsix archive (missing extension/package.json).");
  const pkg = JSON.parse(await pkgFile.async("string")) as {
    displayName?: string;
    contributes?: { themes?: Array<{ label?: string; uiTheme?: string; path?: string }> };
  };
  const themes = pkg.contributes?.themes ?? [];
  if (themes.length === 0) throw new Error("No VS Code themes found in this .vsix archive.");
  const results: NamedThemeDefinition[] = [];
  for (const entry of themes) {
    const rel = (entry.path ?? "").replace(/^\.\//, "");
    const zipEntry = zip.file(`extension/${rel}`);
    if (!zipEntry) continue;
    const raw = await zipEntry.async("string");
    const theme = parseVsCodeThemeJson(
      raw,
      entry.label || pkg.displayName || file.name,
      `VSIX (${file.name})`,
    );
    if (entry.uiTheme === "vs") theme.mode = "light";
    results.push(theme);
  }
  if (results.length === 0) throw new Error("Could not read any theme JSON files inside .vsix.");
  return results;
}
