// T3 Code scopes model jumps and usage keys to their respective controls.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { modelSlots } from "@/shared/shortcuts/picker_commands";

interface ShortcutSurface {
  scope: "tool:model-picker" | "tool:usage" | "tool:threads" | "tool:bot-item";
  actions: ReadonlyMap<string, (event: KeyboardEvent) => void>;
}

// Portals can outlive their owner for a closing animation. Only a mounted
// root may claim the events inside it. A nested layer keeps its own keys.
const surfaces = new WeakMap<Element, ShortcutSurface>();
export function registerShortcutSurface(element: HTMLElement, surface: ShortcutSurface) {
  surfaces.set(element, surface);
  return () => {
    if (surfaces.get(element) === surface) surfaces.delete(element);
  };
}

export function shortcutSurface(target: EventTarget | null) {
  if (
    !(target instanceof Element) ||
    target.closest(
      "[hidden],[inert],[aria-hidden=true],[data-tab-kept],[role=dialog][data-state=closed],[data-misty-layer-portal][data-state=closed],.xterm,.cm-editor,[data-private-editor]",
    )
  )
    return;
  for (let el: Element | null = target; el; el = el.parentElement) {
    const found = surfaces.get(el);
    if (found) return found;
    if (el.matches("[role=dialog],[role=alertdialog],[role=menu],[data-misty-layer-portal]"))
      return;
  }
}

export function registerModelShortcuts(
  element: HTMLElement,
  select: (index: number) => void,
  picker?: { close(): void; switchProvider?(direction: 1 | -1): void },
) {
  const actions = new Map<string, () => void>(
    modelSlots.map((n) => ["modelPicker.jump." + n, () => select(n - 1)]),
  );
  if (picker) actions.set("modelPicker.toggle", picker.close);
  if (picker?.switchProvider) {
    actions.set("modelPicker.previousProvider", () => picker.switchProvider?.(-1));
    actions.set("modelPicker.nextProvider", () => picker.switchProvider?.(1));
  }
  return registerShortcutSurface(element, { scope: "tool:model-picker", actions });
}
