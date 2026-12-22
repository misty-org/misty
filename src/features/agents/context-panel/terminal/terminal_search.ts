// Adapted from Orca terminal-pane/search/{terminal-search-options,terminal-search-safe-find}
// and lib/text-search/find-query-bounds (MIT, Copyright (c) 2026 Lovecast Inc.).
import type { ISearchOptions, SearchAddon } from "@xterm/addon-search";
import type { ITheme } from "@xterm/xterm";

function terminalRgb(value?: string) {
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

export function validTerminalQuery(query: string) {
  return query.length <= 2048 && new TextEncoder().encode(query).length <= 2048;
}

// xterm only accepts #RRGGBB backgrounds. Resolve the same blends as Misty's
// find highlights against the current terminal palette, including overrides.
export function terminalSearchColors(theme?: ITheme): ISearchOptions["decorations"] {
  const bg = terminalRgb(theme?.background);
  const fg = terminalRgb(theme?.foreground);
  const blend = (weight: number) =>
    bg && fg
      ? "#" +
        fg
          .map((v, i) =>
            Math.round(v * weight + bg[i]! * (1 - weight))
              .toString(16)
              .padStart(2, "0"),
          )
          .join("")
      : undefined;
  const ink = blend(1) ?? "currentColor";
  return {
    matchBackground: blend(0.22),
    matchOverviewRuler: ink,
    activeMatchBackground: blend(0.4),
    activeMatchBorder: ink,
    activeMatchColorOverviewRuler: ink,
  };
}

export function searchTerminal(
  addon: SearchAddon,
  query: string,
  options: ISearchOptions,
  reverse: boolean,
) {
  try {
    return reverse ? addon.findPrevious(query, options) : addon.findNext(query, options);
  } catch (error) {
    // A partial regex is normal while typing. Reflow in a narrow split can
    // also produce a temporarily invalid decoration width in xterm.
    if (
      (options.regex && error instanceof SyntaxError) ||
      (error instanceof Error && /only accepts positive integers/i.test(error.message))
    ) {
      addon.clearDecorations();
      return false;
    }
    throw error;
  }
}
