// Herdr fc0f99a5, client/terminal_geometry.rs and client/terminal_setup.rs.
// Keep a terminal cell grid, not a scaled canvas. xterm owns the CSS-to-
// device-pixel conversion, including fractional scales on a second display.
import type { FitAddon } from "@xterm/addon-fit";
import type { ITerminalOptions, Terminal } from "@xterm/xterm";
import { terminalCellMetrics, uiPx } from "@misty/ui";
import { TERMINAL_FONT_SIZE, terminalFontFamily } from "@/shared/lib/terminal/appearance";
import type { XtermModules } from "@/shared/lib/terminal/xterm_loader";
import { hiddenPanel, waitForFontLoad } from "./terminal_dom";
import { herdrKeyboard } from "./herdr_keyboard";

export function terminalTypography(herdr: boolean) {
  const family = terminalFontFamily();
  // Preserve the selected mono stack. These fallbacks cover status and
  // branch marks on machines with a symbols font but no patched code font.
  const fontFamily = herdr
    ? family.replace(/,\s*monospace$/i, "") +
      ', "Symbols Nerd Font Mono", "Noto Sans Symbols 2", "Segoe UI Symbol", "Apple Symbols", monospace'
    : family;
  return { fontFamily, fontSize: uiPx(TERMINAL_FONT_SIZE) };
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

export function herdrGridOptions(): ITerminalOptions {
  return {
    // The TUI owns scrollback and mouse wheel handling. FitAddon otherwise
    // reserves a shell scrollbar even on the alternate screen.
    scrollback: 0,
    rescaleOverlappingGlyphs: true,
    drawBoldTextInBrightColors: false,
    ...terminalCellMetrics,
    // Explicitly support the client's CSI 16 t query even when the optional
    // image addon isn't available. No window or clipboard control.
    windowOptions: { getCellSizePixels: true },
  };
}

// WebGL rounds widths to whole device pixels. Use the same renderer during
// the handshake and on screen, falling back to xterm's DOM renderer.
export function loadTerminalRenderer(term: Terminal, WebglAddon: XtermModules["WebglAddon"]) {
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => webgl.dispose());
    term.loadAddon(webgl);
  } catch {}
}

export function herdrGrid(fit: FitAddon) {
  // A hidden container can still yield xterm's minimum 2 x 1 proposal.
  const size = fit.proposeDimensions();
  if (
    !size ||
    !Number.isFinite(size.cols) ||
    !Number.isFinite(size.rows) ||
    size.cols <= 2 ||
    size.rows < 2
  )
    return;
  return size;
}

export function fitTerminalGrid(
  host: HTMLElement,
  fit: FitAddon,
  herdr: boolean,
  awaitingPeer = false,
) {
  if (herdr) {
    // The paired viewer keeps its own host inert until a verified snapshot
    // arrives. Fit before decoding it to avoid wrapping a large replay into
    // xterm's default 80x24 buffer. An inert ancestor still blocks attachment.
    if (!host.isConnected || host.parentElement?.closest(hiddenPanel)) return false;
    if (host.matches(awaitingPeer ? '[hidden], [aria-hidden="true"]' : hiddenPanel)) return false;
    if (!herdrGrid(fit)) return false;
  }
  fit.fit();
  return true;
}

// WebGL loss switches xterm to DOM metrics. Fitting synchronously from
// the screen's own size notification would resize the observed surface
// during delivery. Keep the first fit and outer pane resizes immediate.
export function observeTerminalSize(
  host: HTMLElement,
  screen: Element | undefined,
  fit: () => void,
) {
  let frame: number | undefined;
  let disposed = false;
  const observer = new ResizeObserver((entries) => {
    if (disposed) return;
    if (screen && entries.some((entry) => entry.target === screen)) {
      if (frame === undefined)
        frame = requestAnimationFrame(() => {
          frame = undefined;
          if (!disposed) fit();
        });
      return;
    }
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = undefined;
    fit();
  });
  observer.observe(host);
  if (screen) observer.observe(screen);
  return {
    dispose() {
      disposed = true;
      observer.disconnect();
      if (frame !== undefined) cancelAnimationFrame(frame);
    },
  };
}

export function measureTerminalFont(term: Terminal) {
  const family = term.options.fontFamily!;
  // xterm measures glyphs when the family changes, even when a web font
  // has replaced a fallback without changing the stack's CSS spelling.
  term.options.fontFamily = family + ", monospace";
  term.options.fontFamily = family;
}

export function terminalFontMetrics(term: Terminal, herdr: boolean, onChange: () => void) {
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
    update() {
      if (!herdr || disposed) return;
      const { fontFamily, fontSize } = terminalTypography(true);
      if (fontFamily === term.options.fontFamily && fontSize === term.options.fontSize) return;
      term.options.fontFamily = fontFamily;
      term.options.fontSize = fontSize;
      onChange();
      loaded();
    },
    dispose() {
      disposed = true;
    },
  };
}

export type TerminalPixels = { width: number; height: number };
export type TerminalGrid = { cols: number; rows: number; pixels?: TerminalPixels };

// Herdr reads TIOCGWINSZ and integer-divides by the grid. Match xterm's
// CSI 16 t reply (rounded CSS cell dimensions), including fractional DPR.
// The containing pane may have padding, unused space or a hidden sibling.
export function terminalGrid(term: Terminal, localHerdr: boolean): TerminalGrid {
  const { cols, rows } = term;
  const screen = localHerdr && term.element?.querySelector<HTMLElement>(".xterm-screen");
  if (screen && cols > 2 && cols <= 500 && rows >= 2 && rows <= 250) {
    const x = Math.round(screen.clientWidth / cols);
    const y = Math.round(screen.clientHeight / rows);
    const width = x * cols;
    const height = y * rows;
    if (x > 0 && y > 0 && x <= 256 && y <= 256 && width <= 65535 && height <= 65535)
      return { cols, rows, pixels: { width, height } };
  }
  return { cols, rows };
}

export function pixelArgs(grid: TerminalGrid): [] | [TerminalPixels] {
  return grid.pixels ? [grid.pixels] : [];
}

// Herdr checks the host grid every 100ms. Send the newest size at most
// once per poll while a split moves. Shells retain their trailing debounce.
export function terminalResizeReporter(
  herdr: boolean,
  paired: boolean,
  measure: () => TerminalGrid | undefined,
  send: (size: TerminalGrid) => Promise<void>,
  failed: (error: unknown) => void,
) {
  let timer: number | undefined;
  let last: TerminalGrid | undefined;
  let sending = false;
  let changed = false;
  let firstGrid = false;
  let generation = 0;
  const report = () => {
    timer = undefined;
    const size = measure();
    if (!size) return;
    firstGrid = false;
    if (!herdr) {
      void send(size).catch(failed);
      return;
    }
    if (
      last &&
      size.cols === last.cols &&
      size.rows === last.rows &&
      size.pixels?.width === last.pixels?.width &&
      size.pixels?.height === last.pixels?.height
    )
      return;
    const owner = generation;
    sending = true;
    void send(size)
      .then(
        () => {
          if (owner === generation) last = size;
        },
        (error) => {
          if (owner === generation) failed(error);
        },
      )
      .finally(() => {
        sending = false;
        if (changed) {
          changed = false;
          schedule();
        }
      });
  };
  const schedule = () => {
    if (herdr && sending) {
      changed = true;
      return;
    }
    if (firstGrid) {
      clearTimeout(timer);
      return report();
    }
    if (herdr && timer !== undefined) return;
    clearTimeout(timer);
    timer = window.setTimeout(report, herdr && !paired ? 100 : 150);
  };
  return {
    schedule,
    attached() {
      // The paired host is inert until its verified snapshot is complete.
      // If React hasn't lifted that guard yet, the visibility observer
      // reports the first usable grid immediately, before normal debouncing.
      firstGrid = herdr;
      schedule();
    },
    cancel() {
      generation++;
      clearTimeout(timer);
      timer = undefined;
      last = undefined;
      firstGrid = false;
      changed = false;
    },
  };
}

// Herdr fc0f99a5, input/parse.rs::parse_kitty_key_sequence and pane/input.rs.
// xterm drops Ctrl+Shift+letter. Preserve the modifier for Herdr to encode
// for the focused pane, leaving browser clipboard shortcuts alone.
function herdrControlLetter(event: KeyboardEvent) {
  if (!event.ctrlKey || !/^\p{Letter}$/u.test(event.key)) return;
  const layout = event.key.toLowerCase();
  if (!/^\p{Letter}$/u.test(layout)) return;
  const code = layout.codePointAt(0)!;
  if (event.shiftKey) {
    if (/^[cv]$/.test(layout) || /^Key[CV]$/.test(event.code)) return;
    return code;
  }
  // Report the layout character and the physical key together. The terminal's
  // parser decides which scripts and chords can use the physical shortcut.
  // Preserve xterm's ordinary ASCII control bytes, including Ctrl+B.
  if (code < 128 || !/^Key[A-Z]$/.test(event.code)) return;
  return code + "::" + event.code.toLowerCase().charCodeAt(3);
}

// Herdr fc0f99a5, input/mouse.rs::HostGeometry::cell rejects zero on either
// axis. xterm 6 emits zero-based CSS pixels for SGR 1016. Use the same grid
// as the PTY and normalize only xterm's synchronous mouse reports. Keyboard,
// paste and programmatic input can legally contain identical text.
function pixelPointer(term: Terminal, enabled: () => boolean) {
  const host = term.element;
  const doc = host?.ownerDocument;
  let current: MouseEvent | undefined;
  const stopDrag = () => {
    doc?.removeEventListener("mousemove", observe, true);
    doc?.removeEventListener("mouseup", observe, true);
  };
  function observe(event: MouseEvent) {
    if (event.currentTarget === doc && !event.buttons) stopDrag();
    if (!enabled()) return;
    // Horizontal wheel packets below already use the PTY's pixel grid.
    if (event instanceof WheelEvent && Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;
    current = event;
    if (event.type === "mousedown") {
      // xterm tracks an active drag even outside the original view.
      doc?.addEventListener("mousemove", observe, true);
      doc?.addEventListener("mouseup", observe, true);
    }
  }
  host?.addEventListener("mousedown", observe, true);
  host?.addEventListener("mousemove", observe, true);
  host?.addEventListener("wheel", observe, true);
  return {
    normalize(data: string) {
      const event = current;
      if (!event?.eventPhase || !data.startsWith("\x1b[<")) return data;
      current = undefined;
      const report = /^(\d{1,3});\d+;\d+([Mm])$/.exec(data.slice(3));
      if (!report) return data;
      const rect = host?.querySelector(".xterm-screen")?.getBoundingClientRect();
      const pixels = terminalGrid(term, true).pixels;
      if (!rect?.width || !rect.height || !pixels) return data;
      const coordinate = (fraction: number, size: number) =>
        Math.max(1, Math.min(size, 1 + Math.floor(fraction * size)));
      const x = coordinate((event.clientX - rect.left) / rect.width, pixels.width);
      const y = coordinate((event.clientY - rect.top) / rect.height, pixels.height);
      return "\x1b[<" + report[1] + ";" + x + ";" + y + report[2];
    },
    dispose() {
      stopDrag();
      host?.removeEventListener("mousedown", observe, true);
      host?.removeEventListener("mousemove", observe, true);
      host?.removeEventListener("wheel", observe, true);
      current = undefined;
    },
  };
}

// Herdr fc0f99a5, raw_input.rs::parse_mouse_cb and input/mouse.rs.
// xterm handles vertical wheel reports but drops horizontal motion. Observe
// DECSET/DECRST without consuming them, since xterm only exposes capture mode.
function herdrMouse(term: Terminal, active: () => boolean) {
  let sgr = 0;
  let remainder = 0;
  const pointer = pixelPointer(term, () => sgr === 1016 && active());
  const mode = (enable: boolean) =>
    term.parser?.registerCsiHandler({ prefix: "?", final: enable ? "h" : "l" }, (params) => {
      for (const param of params) {
        if (param === 1006 || param === 1016) {
          sgr = enable ? param : 0;
          remainder = 0;
        }
      }
      return false;
    });
  const handlers = [
    mode(true),
    mode(false),
    term.parser?.registerEscHandler({ final: "c" }, () => {
      sgr = remainder = 0;
      return false;
    }),
  ];
  term.attachCustomWheelEventHandler((event) => {
    // Without mouse reporting xterm turns wheel motion into arrow keys.
    // Never recall shell history during a reconnect or with capture off.
    const mode = term.modes.mouseTrackingMode;
    if (!active() || (mode !== "vt200" && mode !== "drag" && mode !== "any")) {
      remainder = 0;
      return false;
    }
    if (!sgr || Math.abs(event.deltaX) <= Math.abs(event.deltaY)) return true;
    if (event.ctrlKey || event.metaKey || event.defaultPrevented) return false;
    const screen = term.element?.querySelector<HTMLElement>(".xterm-screen");
    if (!screen) return false;
    const rect = screen.getBoundingClientRect();
    const x = (event.clientX - rect.left) / rect.width;
    const y = (event.clientY - rect.top) / rect.height;
    if (!(x >= 0 && x < 1 && y >= 0 && y < 1)) return false;
    // Accumulate sub-cell trackpad motion, emitting at most one report per event.
    if (event.deltaMode === WheelEvent.DOM_DELTA_PIXEL) {
      if (Math.sign(event.deltaX) !== Math.sign(remainder)) remainder = 0;
      remainder += (event.deltaX * term.cols) / rect.width;
      if (Math.abs(remainder) < 1) return false;
      remainder %= 1;
    }
    const pixels = sgr === 1016 ? terminalGrid(term, true).pixels : undefined;
    if (sgr === 1016 && !pixels) return false;
    const col = 1 + Math.floor(x * (pixels?.width ?? term.cols));
    const row = 1 + Math.floor(y * (pixels?.height ?? term.rows));
    const button = (event.deltaX < 0 ? 66 : 67) | (event.shiftKey ? 4 : 0) | (event.altKey ? 8 : 0);
    term.input("\x1b[<" + button + ";" + col + ";" + row + "M", true);
    return false;
  });
  return {
    normalize: pointer.normalize,
    dispose() {
      pointer.dispose();
      for (const handler of handlers) handler?.dispose();
    },
  };
}

// Herdr fc0f99a5, client/config_reload.rs, input/parse.rs and pane/terminal.rs.
// The TUI owns capture, copy mode and scrollback on the alternate screen.
export function herdrInput(term: Terminal, active: () => boolean, local: boolean) {
  const keyboard = term.parser ? herdrKeyboard(term, active, local) : undefined;
  term.attachCustomKeyEventHandler((event) => {
    if (keyboard?.handle(event)) return false;
    if (
      event.type !== "keydown" ||
      event.defaultPrevented ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.metaKey ||
      event.getModifierState("AltGraph")
    )
      return true;
    // xterm consumes Shift+Page in its (empty) scrollback and silently
    // drops Alt from Page keys. Send the modified xterm tilde sequence.
    const page = event.key === "PageUp" || event.key === "PageDown";
    let code: string | number | undefined;
    if (page && (event.shiftKey || event.altKey)) code = event.key === "PageUp" ? 5 : 6;
    else if (event.altKey) return true;
    // CSI-u keeps the other keys distinct from Ctrl+H, Tab and Enter,
    // and preserves Ctrl+/ for editors. Herdr re-encodes for each pane.
    else if (event.key === "Enter" && (event.ctrlKey || event.shiftKey)) code = 13;
    else if (event.key === "Backspace" && event.ctrlKey) code = 127;
    else if (event.key === "Tab" && event.ctrlKey) code = 9;
    else if (event.key === "/" && event.ctrlKey && !event.shiftKey) code = 47;
    else code = herdrControlLetter(event);
    if (code === undefined) return true;
    if (!active()) return false;
    event.preventDefault();
    event.stopPropagation();
    const modifier =
      1 + (event.shiftKey ? 1 : 0) + (event.altKey ? 2 : 0) + (event.ctrlKey ? 4 : 0);
    term.input("\x1b[" + code + ";" + modifier + (page ? "~" : "u"), true);
    return false;
  });
  const mouse = herdrMouse(term, active);
  return {
    reset: () => keyboard?.reset(),
    forget: () => keyboard?.forget(),
    normalize: mouse.normalize,
    dispose() {
      keyboard?.dispose();
      mouse.dispose();
    },
  };
}
