import type { KeyboardEvent } from "react";
import { isMacPlatform } from "./links";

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
