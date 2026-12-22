import type { KeyboardEvent } from "react";
import { isMacPlatform } from "./links";
import { findInDirection, type Navigation, type TileLayout } from "./tile_layout";

export type TerminalCommand = "prefix" | "resize" | null;

// Herdr src/config/model.rs KeysConfig::default and src/client/shell/actions.rs.
// Only the Shells client uses these prefix keys. A second Ctrl+B is literal.
export function readTerminalChord(
  event: KeyboardEvent<HTMLDivElement>,
  command: TerminalCommand,
  setCommand: (mode: TerminalCommand) => void,
) {
  if (
    event.nativeEvent.isComposing ||
    !(event.target instanceof Element) ||
    event.target.closest("[data-terminal-copy], [data-terminal-find], [data-terminal-command]") ||
    !event.target.closest("[data-terminal-pane]")
  )
    return;
  if (!command && event.target.closest(".terminal-host")) {
    const action = terminalCycleKey(event.nativeEvent);
    if (action) {
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) return { key: action, direction: undefined };
      return;
    }
  }
  const key = event.key.toLowerCase();
  const prefix = event.ctrlKey && !event.metaKey && !event.altKey && key === "b";
  if (!command && !prefix) return;
  if (["shift", "control", "alt", "meta"].includes(key)) return;
  if (command && prefix) {
    setCommand(null);
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  if (!command) {
    setCommand("prefix");
    return;
  }
  const nav: Record<string, Navigation> = {
    h: "left",
    j: "down",
    k: "up",
    l: "right",
    arrowleft: "left",
    arrowdown: "down",
    arrowup: "up",
    arrowright: "right",
  };
  if (command !== "resize" || !nav[key]) setCommand(null);
  if (event.altKey || event.metaKey || event.ctrlKey || key === "escape") return;
  return { key, direction: nav[key] };
}

export function isTerminalFindKey(event: globalThis.KeyboardEvent) {
  if (event.isComposing || event.altKey || event.key.toLowerCase() !== "f") return false;
  return isMacPlatform()
    ? event.metaKey && !event.ctrlKey && !event.shiftKey
    : event.ctrlKey && !event.metaKey && event.shiftKey;
}

// T3 packages/shared/src/keybindings.ts, scoped to the terminal holding focus.
export function terminalCycleKey(event: globalThis.KeyboardEvent) {
  if (event.isComposing || event.getModifierState("AltGraph")) return;
  const matched = isMacPlatform()
    ? event.metaKey && event.shiftKey && !event.ctrlKey && !event.altKey
    : event.ctrlKey && event.altKey && !event.metaKey && !event.shiftKey;
  if (!matched) return;
  if (event.code === "BracketLeft" || event.key === "[" || event.key === "{")
    return "cyclePrevious";
  if (event.code === "BracketRight" || event.key === "]" || event.key === "}") return "cycleNext";
}

export function scrollTerminalKey(event: globalThis.KeyboardEvent) {
  return (
    !event.isComposing &&
    event.metaKey &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.shiftKey &&
    isMacPlatform() &&
    (event.key === "ArrowUp" || event.key === "ArrowDown")
  );
}

export function findMatchKey(event: globalThis.KeyboardEvent) {
  const mod = isMacPlatform() ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  return mod && !event.altKey && !event.isComposing && event.key.toLowerCase() === "g";
}

export function chatTerminalKey(event: globalThis.KeyboardEvent) {
  const cycle = terminalCycleKey(event);
  if (cycle) return cycle;
  if (!isMacPlatform() || !event.metaKey || event.ctrlKey || event.altKey || event.isComposing)
    return;
  const key = event.key.toLowerCase();
  if (key === "d") return event.shiftKey ? "vertical" : "horizontal";
  if (key === "n" && !event.shiftKey) return "new";
}

export const cycle = (ids: string[], current: string, backward: boolean) =>
  ids[(ids.indexOf(current) + (backward ? -1 : 1) + ids.length) % ids.length]!;

export function adjacentPane(root: HTMLElement | null, layout: TileLayout, nav: Navigation) {
  const rects = new Map<string, DOMRect>();
  root?.querySelectorAll<HTMLElement>("[data-terminal-pane]").forEach((element) => {
    rects.set(element.dataset.terminalPane!, element.getBoundingClientRect());
  });
  return findInDirection(layout, nav, rects);
}
