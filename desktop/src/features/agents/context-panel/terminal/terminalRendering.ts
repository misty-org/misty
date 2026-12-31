// Keep a terminal cell grid, not a scaled canvas. xterm owns the CSS-to-
// device-pixel conversion, including fractional scales on a second display.
import type { Terminal } from "@xterm/xterm";
import { uiPx } from "@misty-ui/desktop";
import { TERMINAL_FONT_SIZE, terminalFontFamily } from "@/shared/lib/terminal/appearance";
import type { XtermModules } from "@/shared/lib/terminal/xtermLoader";
import { waitForFontLoad } from "./terminalDom";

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

export const shellWindowOptions = {
  getCellSizePixels: true,
  getWinSizePixels: true,
  getWinSizeChars: true,
};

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

export type TerminalGrid = {
  cols: number;
  rows: number;
  pixelWidth: number;
  pixelHeight: number;
};

let lastMeasuredGrid: TerminalGrid | null = null;

function clampPixelSize(value: number): number {
  return Number.isFinite(value) && value > 0 ? Math.min(65535, Math.round(value)) : 0;
}

function approxPixelGrid(cols: number, rows: number, fontSize?: number): TerminalGrid {
  const size = fontSize ?? uiPx(TERMINAL_FONT_SIZE);
  return {
    cols,
    rows,
    pixelWidth: clampPixelSize(size * 0.6 * cols),
    pixelHeight: clampPixelSize(size * 1.2 * rows),
  };
}

/** Last measured terminal pane size, or a proportional default before any terminal has mounted. */
export function initialTerminalGrid(): TerminalGrid {
  return lastMeasuredGrid ?? approxPixelGrid(100, 30);
}

export function terminalGrid(term: Terminal): TerminalGrid {
  const cell = term.dimensions?.css.cell;
  if (cell && cell.width > 0 && cell.height > 0) {
    const grid = {
      cols: term.cols,
      rows: term.rows,
      pixelWidth: clampPixelSize(cell.width * term.cols),
      pixelHeight: clampPixelSize(cell.height * term.rows),
    };
    lastMeasuredGrid = grid;
    return grid;
  }
  const canvas = term.dimensions?.css.canvas;
  if (canvas && canvas.width > 0 && canvas.height > 0) {
    const grid = {
      cols: term.cols,
      rows: term.rows,
      pixelWidth: clampPixelSize(canvas.width),
      pixelHeight: clampPixelSize(canvas.height),
    };
    lastMeasuredGrid = grid;
    return grid;
  }
  // Never mix the host container's pixel rect with unfitted cols/rows (that distorts
  // ws_xpixel/ws_col vs ws_ypixel/ws_row). Use a clean monospace cell ratio until xterm measures.
  return approxPixelGrid(term.cols, term.rows, term.options.fontSize);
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
