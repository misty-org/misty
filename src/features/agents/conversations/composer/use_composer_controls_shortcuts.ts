// Adapted from T3 Code composerShortcuts.ts and ChatComposer.tsx (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import type { RefObject } from "react";
import { useShortcutHandler } from "@/features/shortcuts";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";

export type LatestQueueEdit = (field: HTMLTextAreaElement) => boolean;

type Control = {
  open(): void;
  openEffort?(): boolean;
  stepEffort?(direction: 1 | -1): boolean;
};
const controls = new WeakMap<HTMLElement, Control>();

// ActionBar also renders inert copies for measuring both button sizes.
export function registerComposerControl(node: HTMLElement, control: Control) {
  controls.set(node, control);
  return () => {
    if (controls.get(node) === control) controls.delete(node);
  };
}

function visibleControl(field: HTMLTextAreaElement, id: string) {
  const root = field.closest("[data-slot=message-composer]");
  const nodes = root?.querySelectorAll<HTMLElement>('[data-composer-control="' + id + '"]');
  for (const node of nodes ?? []) {
    if (
      node.closest("[inert],[hidden],[aria-hidden=true],[data-measure]") ||
      node.matches(":disabled,[aria-disabled=true]") ||
      node.checkVisibility?.({ visibilityProperty: true }) === false
    )
      continue;
    const control = controls.get(node);
    if (control) return control;
  }
}

export type WorkspacePickerKey = "workspace" | "branch" | "previousWorktree";
export function useComposerControlsShortcuts(
  textarea: RefObject<HTMLTextAreaElement | null>,
  account: string,
  enabled: boolean,
  edit?: RefObject<LatestQueueEdit | null>,
  workspace?: (action: WorkspacePickerKey) => void,
) {
  const generation = readAPISessionGeneration();
  function focused() {
    const field = textarea.current;
    return enabled &&
      account &&
      field &&
      document.activeElement === field &&
      !field.disabled &&
      !field.readOnly &&
      !isAPISessionTransitioning() &&
      !isAPISignedOut() &&
      generation === readAPISessionGeneration() &&
      readAPIAccountId() === account &&
      !field.closest(
        "[inert],[hidden],[aria-hidden=true],[data-tab-kept],.xterm,.cm-editor,[data-browser-shortcuts]",
      ) &&
      !document.querySelector(
        "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed])",
      )
      ? field
      : undefined;
  }
  const handle =
    (action: (field: HTMLTextAreaElement) => boolean) =>
    ({ event }: { event: KeyboardEvent }) => {
      const field = focused();
      if (
        !field ||
        event.target !== field ||
        event.defaultPrevented ||
        event.repeat ||
        event.isComposing ||
        event.keyCode === 229 ||
        event.getModifierState("AltGraph")
      )
        return false;
      return action(field);
    };
  const ready = () => !!focused();
  const open = (id: string) =>
    handle((field) => {
      const control = visibleControl(field, id);
      if (!control) return false;
      control.open();
      return true;
    });
  const step = (direction: 1 | -1) =>
    handle(
      (field) =>
        !/\bultrathink\b/i.test(field.value) &&
        !!visibleControl(field, "model")?.stepEffort?.(direction),
    );
  useShortcutHandler("modelPicker.toggle", open("model"), ready);
  useShortcutHandler("composer.host", open("device"), ready);
  const openWorkspace = (which: WorkspacePickerKey) =>
    handle(() => {
      if (!workspace) return false;
      workspace(which);
      return true;
    });
  const canChoose = () => !!workspace && ready();
  useShortcutHandler("composer.workspace", openWorkspace("workspace"), canChoose);
  useShortcutHandler("composer.branch", openWorkspace("branch"), canChoose);
  useShortcutHandler("composer.previousWorktree", openWorkspace("previousWorktree"), canChoose);
  useShortcutHandler("composer.mode", open("mode"), ready);
  useShortcutHandler(
    "composer.effort",
    handle((field) => !!visibleControl(field, "model")?.openEffort?.()),
    ready,
  );
  useShortcutHandler("composer.increaseEffort", step(1), ready);
  useShortcutHandler("composer.decreaseEffort", step(-1), ready);
  useShortcutHandler(
    "thread.editQueuedMessage",
    handle(
      (field) => field.selectionStart === 0 && field.selectionEnd === 0 && !!edit?.current?.(field),
    ),
    ready,
  );
}
