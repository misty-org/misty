// Adapted from Orca rail-page-search-shortcut.ts and use-settings-keyboard-navigation.ts.
// MIT © 2026 Lovecast Inc. Keep native browser Find and nested editors independent.
import { pageSearchCommands } from "@/shared/shortcuts/workbench_commands";
import type { ShortcutCommandDefinition } from "@/shared/shortcuts/registry";

const hidden = "[hidden],[inert],[aria-hidden=true],[data-tab-kept],[data-state=closed]";
const blockingLayer =
  "[role=dialog],[role=alertdialog],[role=menu],[role=listbox],[data-misty-layer-portal]";
function visible(node: HTMLElement) {
  return (
    !node.closest(hidden) &&
    node.getClientRects().length > 0 &&
    (node.checkVisibility?.({ checkVisibilityCSS: true }) ?? true)
  );
}

export function pageSearchSurface(
  event: KeyboardEvent,
  matches: (command: ShortcutCommandDefinition) => boolean,
) {
  if (event.isComposing || event.keyCode === 229 || event.getModifierState("AltGraph")) return;
  const commands = pageSearchCommands.filter(matches);
  if (!commands.length) return;
  const target = event.target instanceof Element ? event.target : document.activeElement;
  if (target?.closest(hidden + ",.xterm,.cm-editor,[data-private-editor],[data-browser-shortcuts]"))
    return;
  const layers = Array.from(document.querySelectorAll<HTMLElement>(blockingLayer)).filter(visible);
  const pane =
    target?.closest("[data-workspace-pane]") ??
    document.querySelector("[data-workspace-pane][data-pane-focused=true]");
  const fields = Array.from(
    document.querySelectorAll<HTMLInputElement>("input[data-find-scope]"),
  ).filter((input) => {
    if (input.disabled || !visible(input) || layers.some((layer) => !layer.contains(input)))
      return false;
    const owner = input.closest("[data-workspace-pane]");
    if (owner && pane && owner !== pane) return false;
    if (input.dataset.findScope === "settings") {
      return (
        !layers.length ||
        !!input.closest("[data-slot=workspace-overlay-panel],[data-workspace-overlay]")
      );
    }
    if (layers.length || (pane && !owner)) return false;
    if (
      target !== input &&
      target?.closest(
        "input,textarea,select,[contenteditable]:not([contenteditable=false]),[role=textbox]",
      )
    )
      return false;
    return true;
  });
  // Two visible filters and no focused pane is ambiguous. Never select a
  // neighboring split based on DOM order.
  if (fields.length !== 1) return;
  const field = fields[0];
  const id = field.dataset.findScope === "settings" ? "settings.search" : "page.search";
  if (!commands.some((command) => command.id === id)) return;
  return {
    scope: id === "settings.search" ? ("tool:settings" as const) : ("tool:page" as const),
    actions: new Map([
      [
        id,
        () => {
          field.focus();
          field.select();
        },
      ],
    ]),
  };
}
