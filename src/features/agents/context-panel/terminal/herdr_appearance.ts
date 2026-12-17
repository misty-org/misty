// Herdr fc0f99a5, src/terminal_theme.rs and client/terminal_geometry.rs.
// xterm handles OSC 10/11 and the palette. Supply the missing appearance
// query and opt-in reports for the embedded client's theme switcher.
import type { Terminal, ITheme } from "@xterm/xterm";

export function terminalRgb(value?: string) {
  const color = value?.trim() ?? "";
  const hex = color.match(/^#([a-f0-9]{6}|[a-f0-9]{8}|[a-f0-9]{3,4})$/i)?.[1];
  const digits = hex && hex.length < 5 ? hex.replace(/./g, "$&$&") : hex;
  return digits
    ? [0, 2, 4].map((offset) => Number.parseInt(digits.slice(offset, offset + 2), 16))
    : color
        .match(/^rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/i)
        ?.slice(1)
        .map(Number);
}

function report(theme?: ITheme) {
  const rgb = terminalRgb(theme?.background);
  const light =
    rgb && rgb.length >= 3
      ? rgb[0]! * 299 + rgb[1]! * 587 + rgb[2]! * 114 >= 128000
      : document.documentElement.dataset.theme === "light";
  return light ? "\x1b[?997;2n" : "\x1b[?997;1n";
}

export function herdrAppearance(
  term: Terminal,
  send: (bytes: string) => void,
  active: () => boolean = () => true,
) {
  let enabled = false;
  let pending = false;
  let current = report(term.options.theme);
  const respond = () => {
    // Snapshots may include several queries before approval or while hidden.
    // Only carry the current subscription forward, never old input bytes.
    if (!active()) {
      pending = enabled;
      return;
    }
    pending = false;
    send(current);
  };
  const mode = (enable: boolean) =>
    term.parser.registerCsiHandler({ prefix: "?", final: enable ? "h" : "l" }, (params) => {
      if (!params.includes(2031)) return false;
      enabled = enable;
      if (!enabled) pending = false;
      return params.length === 1;
    });
  const handlers = [
    mode(true),
    mode(false),
    term.parser.registerCsiHandler({ prefix: "?", final: "n" }, (params) => {
      if (params.length !== 1 || params[0] !== 996) return false;
      respond();
      return true;
    }),
  ];
  return {
    refresh() {
      if (pending) respond();
    },
    reset() {
      pending = false;
      enabled = false;
    },
    changed() {
      const next = report(term.options.theme);
      if (next === current) return;
      current = next;
      if (enabled) respond();
    },
    dispose() {
      for (const handler of handlers) handler.dispose();
    },
  };
}
