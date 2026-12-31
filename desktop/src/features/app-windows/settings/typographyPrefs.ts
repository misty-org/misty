export type TerminalCursorStyle = "bar" | "block" | "underline";

export interface TypographyPreferences {
  interfaceFont: string;
  codeFont: string;
  terminalFont: string;
  /** Explicit terminal font size in px, or null to preserve Misty's default (12.5). */
  terminalFontSize: number | null;
  ligatures: boolean;
  cursorStyle: TerminalCursorStyle;
  cursorBlink: boolean;
}

const TYPOGRAPHY_KEY = "misty.appearance.typography.v1";
export const typographyChangedEvent = "misty:typography-changed";

export const DEFAULT_TYPOGRAPHY: TypographyPreferences = {
  interfaceFont: "system",
  codeFont: "system",
  terminalFont: "system",
  terminalFontSize: null,
  ligatures: true,
  cursorStyle: "bar",
  cursorBlink: true,
};

export function readTypographyPrefs(): TypographyPreferences {
  try {
    const raw = window.localStorage.getItem(TYPOGRAPHY_KEY);
    if (!raw) return DEFAULT_TYPOGRAPHY;
    const parsed = JSON.parse(raw) as Partial<TypographyPreferences>;
    return {
      interfaceFont: parsed.interfaceFont || "system",
      codeFont: parsed.codeFont || "system",
      terminalFont: parsed.terminalFont || "system",
      terminalFontSize:
        typeof parsed.terminalFontSize === "number" &&
        parsed.terminalFontSize >= 10 &&
        parsed.terminalFontSize <= 24
          ? parsed.terminalFontSize
          : null,
      ligatures: parsed.ligatures !== false,
      cursorStyle:
        parsed.cursorStyle === "block" ||
        parsed.cursorStyle === "underline" ||
        parsed.cursorStyle === "bar"
          ? parsed.cursorStyle
          : "bar",
      cursorBlink: parsed.cursorBlink !== false,
    };
  } catch {
    return DEFAULT_TYPOGRAPHY;
  }
}

export function applyTypographyPrefs(prefs: TypographyPreferences) {
  const root = document.documentElement;
  if (prefs.interfaceFont && prefs.interfaceFont !== "system") {
    root.style.setProperty("--font-sans", `"${prefs.interfaceFont}", system-ui, sans-serif`);
  } else {
    root.style.removeProperty("--font-sans");
  }
  if (prefs.codeFont && prefs.codeFont !== "system") {
    root.style.setProperty("--font-mono", `"${prefs.codeFont}", ui-monospace, monospace`);
  } else {
    root.style.removeProperty("--font-mono");
  }
  root.style.fontVariantLigatures = prefs.ligatures ? "normal" : "none";
}

export function writeTypographyPrefs(next: TypographyPreferences) {
  try {
    window.localStorage.setItem(TYPOGRAPHY_KEY, JSON.stringify(next));
  } catch {}
  applyTypographyPrefs(next);
  window.dispatchEvent(new CustomEvent(typographyChangedEvent, { detail: next }));
}

export async function listInstalledFonts(): Promise<string[]> {
  const defaults = [
    "Inter",
    "SF Pro Text",
    "SF Mono",
    "JetBrains Mono",
    "Fira Code",
    "Cascadia Code",
    "IBM Plex Sans",
    "IBM Plex Mono",
    "Geist",
    "Geist Mono",
    "Menlo",
    "Consolas",
    "Source Code Pro",
  ];
  try {
    const queryLocalFonts = (
      window as unknown as { queryLocalFonts?: () => Promise<Array<{ family: string }>> }
    ).queryLocalFonts;
    if (typeof queryLocalFonts === "function") {
      const fonts = await queryLocalFonts();
      const set = new Set(defaults);
      for (const f of fonts) {
        if (f.family) set.add(f.family);
      }
      return [...set].sort((a, b) => a.localeCompare(b));
    }
  } catch {}
  return defaults;
}

if (typeof document !== "undefined") {
  applyTypographyPrefs(readTypographyPrefs());
}
