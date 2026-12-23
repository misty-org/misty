// Keep a terminal cell grid, not a scaled canvas. xterm owns the CSS-to-
// device-pixel conversion, including fractional scales on a second display.
import type { Terminal } from "@xterm/xterm";
import { uiPx } from "@misty/ui";
import { TERMINAL_FONT_SIZE, terminalFontFamily } from "@/shared/lib/terminal/appearance";
import type { XtermModules } from "@/shared/lib/terminal/xterm_loader";
import { waitForFontLoad } from "./terminal_dom";

export function terminalTypography() {
  return { fontFamily: terminalFontFamily(), fontSize: uiPx(TERMINAL_FONT_SIZE) };
}

const IMAGE_SEQUENCE_LIMIT = 8 * 1024 * 1024;
const IMAGE_STORAGE_MB = 32;

export const inlineImageOptions = {
  enableSizeReports: false,
  showPlaceholder: false,
  storageLimit: IMAGE_STORAGE_MB,
  pixelLimit: (IMAGE_STORAGE_MB * 1000000) / 4,
  sixelSizeLimit: IMAGE_SEQUENCE_LIMIT,
  iipSizeLimit: IMAGE_SEQUENCE_LIMIT,
  kittySizeLimit: IMAGE_SEQUENCE_LIMIT,
  // Kitty file and shared-memory transfers need a host file reader Misty doesn't have, so tools
  // are not told Kitty exists and fall back to Sixel or iTerm images.
  kittySupport: false,
};

export const shellWindowOptions = { getCellSizePixels: true, getWinSizePixels: true };

// WebGL rounds widths to whole device pixels. Use the same renderer during
// the handshake and on screen, falling back to xterm's DOM renderer.
export function loadTerminalRenderer(term: Terminal, WebglAddon: XtermModules["WebglAddon"]) {
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => webgl.dispose());
    term.loadAddon(webgl);
  } catch {}
}

export function observeTerminalSize(host: HTMLElement, fit: () => void) {
  const observer = new ResizeObserver(fit);
  observer.observe(host);
  return { dispose: () => observer.disconnect() };
}

export function measureTerminalFont(term: Terminal) {
  const family = term.options.fontFamily!;
  // xterm measures glyphs when the family changes, even when a web font
  // has replaced a fallback without changing the stack's CSS spelling.
  term.options.fontFamily = family + ", monospace";
  term.options.fontFamily = family;
}

export function terminalFontMetrics(term: Terminal, onChange: () => void) {
  let version = 0;
  let disposed = false;
  const measure = () => measureTerminalFont(term);
  const loaded = () => {
    const token = ++version;
    void waitForFontLoad(term.options.fontFamily!, term.options.fontSize!).then(() => {
      if (disposed || token !== version) return;
      measure();
      onChange();
    });
  };
  return {
    loaded,
    measure,
    dispose() {
      disposed = true;
    },
  };
}

export type TerminalGrid = { cols: number; rows: number };

export function terminalGrid({ cols, rows }: Terminal): TerminalGrid {
  return { cols, rows };
}

export function terminalResizeReporter(
  measure: () => TerminalGrid | undefined,
  send: (size: TerminalGrid) => Promise<void>,
  failed: (error: unknown) => void,
) {
  let timer: number | undefined;
  const report = () => {
    timer = undefined;
    const size = measure();
    if (size) void send(size).catch(failed);
  };
  return {
    schedule() {
      clearTimeout(timer);
      timer = window.setTimeout(report, 150);
    },
    cancel() {
      clearTimeout(timer);
      timer = undefined;
    },
  };
}
