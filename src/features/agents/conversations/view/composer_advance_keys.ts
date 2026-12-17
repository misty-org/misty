// Adapted from T3 Code composer-logic.ts and packages/shared/src/keybindings.ts,
// 3230a8a3 (MIT © 2026 T3 Tools Inc.).
import { shortcutBindingMatches } from "@/features/shortcuts";
import type { SendCommand } from "@/features/agents/channel-threads/composer_advance";

export function advanceBinding(
  event: KeyboardEvent,
  first: boolean,
  requiresModifier: boolean,
): SendCommand | "composer.cycleHost" | undefined {
  if (
    event.isComposing ||
    event.repeat ||
    event.keyCode === 229 ||
    event.defaultPrevented ||
    event.getModifierState("AltGraph") ||
    (!event.metaKey && !event.ctrlKey && !event.altKey)
  )
    return;
  if (first && shortcutBindingMatches("composer.cycleHost", event)) return "composer.cycleHost";
  // Preserve the normal Mod+Enter send preference. Just like T3, adjust
  // the effective chord for this prompt without rewriting the stored keys.
  const shift =
    requiresModifier && event.key === "Enter" && !event.altKey && (event.ctrlKey || event.metaKey);
  if (shift && !event.shiftKey) return;
  const matches = (id: SendCommand) =>
    shortcutBindingMatches(id, event) ||
    (shift &&
      shortcutBindingMatches(
        id,
        new KeyboardEvent("keydown", {
          key: event.key,
          code: event.code,
          ctrlKey: event.ctrlKey,
          metaKey: event.metaKey,
        }),
      ));
  if (first) return matches("composer.sendBackground") ? "composer.sendBackground" : undefined;
  if (matches("composer.sendAndNewThread")) return "composer.sendAndNewThread";
  return matches("composer.sendAndNextThread") ? "composer.sendAndNextThread" : undefined;
}
