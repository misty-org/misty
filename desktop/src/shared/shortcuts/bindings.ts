import { desktopOs } from "@/shared/platform/desktopOs";
import { shortcutMatchesEvent } from "@misty-ui/desktop";
import type { ShortcutBindingPair, ShortcutPlatform, ShortcutScope } from "./registry";

export {
  formatShortcutLabel,
  isEditableShortcutTarget,
  normalizeShortcut,
  shortcutMatchesEvent,
  type ShortcutSlot,
} from "@misty-ui/desktop";

/** Linux uses the same keys as Windows. */
export function detectShortcutPlatform(): ShortcutPlatform {
  return desktopOs() === "macos" ? "macos" : "windows";
}

export function scopesOverlap(left: ShortcutScope, right: ShortcutScope): boolean {
  if (left === right) return true;
  if (left === "global" || right === "global") return true;
  if (left === "workspace" || right === "workspace") return true;
  return false;
}

export function bindingPairMatchesEvent(pair: ShortcutBindingPair, event: KeyboardEvent): boolean {
  return shortcutMatchesEvent(pair.primary, event) || shortcutMatchesEvent(pair.alternate, event);
}
