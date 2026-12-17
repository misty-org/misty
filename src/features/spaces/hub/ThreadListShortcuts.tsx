// T3 Code Sidebar.tsx and Sidebar.logic.ts (3230a8a3). Resolve the
// current rendered order, including project previews and folded groups.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { useLayoutEffect, useRef, useState } from "react";
import { Kbd } from "@misty/ui";
import {
  detectShortcutPlatform,
  registerShortcutSurface,
  useShortcutLabel,
} from "@/features/shortcuts";
import { threadSlots } from "@/shared/shortcuts/navigation_commands";
import type { HubThreadRow } from "./hub_live";

type ThreadActions = { row: HubThreadRow; open(): void; copy(): void; pin(): void; settle(): void };
type Authority = (row: HubThreadRow) => boolean;
const rowSelector = "[data-thread-shortcut-row]";
const hidden = "[hidden],[inert],[aria-hidden=true],[data-tab-kept]";
const rows = new WeakMap<HTMLElement, ThreadActions>();
export function registerThreadRow(node: HTMLElement, actions: ThreadActions) {
  rows.set(node, actions);
  return () => {
    if (rows.get(node) === actions) rows.delete(node);
  };
}

function visibleRows(root: HTMLElement) {
  return Array.from(root.querySelectorAll<HTMLElement>(rowSelector)).filter(
    (node) => rows.has(node) && !node.closest(hidden),
  );
}

// Port of resolveAdjacentThreadId. At an edge, stay in the current list.
export function resolveAdjacentThreadId<T>({
  threadIds,
  currentThreadId,
  direction,
}: {
  threadIds: readonly T[];
  currentThreadId: T | null;
  direction: "previous" | "next";
}): T | null {
  if (threadIds.length === 0) return null;
  if (currentThreadId === null)
    return direction === "previous" ? (threadIds.at(-1) ?? null) : (threadIds[0] ?? null);
  const index = threadIds.indexOf(currentThreadId);
  if (index === -1) return null;
  return threadIds[index + (direction === "previous" ? -1 : 1)] ?? null;
}

function registerList(root: HTMLElement, allowed: Authority) {
  const actions = new Map<string, (event: KeyboardEvent) => void>();
  const add = (
    id: string,
    method: Exclude<keyof ThreadActions, "row">,
    index?: number | "previous" | "next",
  ) => {
    actions.set("thread." + id, (event) => {
      const target = event.target;
      if (
        !(target instanceof HTMLElement) ||
        target !== root.ownerDocument.activeElement ||
        !root.contains(target)
      )
        return;
      const current = target.closest<HTMLElement>(rowSelector);
      const node =
        index === undefined
          ? current
          : typeof index === "number"
            ? visibleRows(root)[index]
            : resolveAdjacentThreadId({
                threadIds: visibleRows(root),
                currentThreadId: current,
                direction: index,
              });
      const action = node && rows.get(node);
      if (action && allowed(action.row)) action[method]();
    });
  };
  for (const slot of threadSlots) add("jump." + slot, "open", slot - 1);
  add("previous", "open", "previous");
  add("next", "open", "next");
  add("pin", "pin");
  add("settle", "settle");
  add("copyReference", "copy");
  return registerShortcutSurface(root, { scope: "tool:threads", actions });
}

function JumpHint({ slot }: { slot: number }) {
  const label = useShortcutLabel("thread.jump." + slot);
  return label ? (
    <Kbd size="micro" aria-hidden>
      {label}
    </Kbd>
  ) : null;
}

export function useThreadListShortcuts(allowed?: Authority) {
  const root = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState<Map<HubThreadRow, number>>();
  const canUse = useRef(allowed);
  useLayoutEffect(() => {
    canUse.current = allowed;
  }, [allowed]);
  const enabled = !!allowed;
  useLayoutEffect(() => {
    const element = root.current;
    if (!enabled || !element) return;
    const permit = (row: HubThreadRow) => !!canUse.current?.(row);
    const release = registerList(element, permit);
    const modifier = detectShortcutPlatform() === "macos" ? "Meta" : "Control";
    let timer: number | undefined;
    const cancel = () => {
      window.clearTimeout(timer);
      timer = undefined;
      observer.disconnect();
      setShown(undefined);
    };
    const observer = new MutationObserver((changes) => {
      if (
        changes.some((change) =>
          [...change.addedNodes, ...change.removedNodes].some(
            (node) =>
              node instanceof Element &&
              (node.matches(rowSelector) || node.querySelector(rowSelector)),
          ),
        )
      )
        cancel();
    });
    const down = (event: KeyboardEvent) => {
      if (
        event.key !== modifier ||
        event.repeat ||
        event.isComposing ||
        event.defaultPrevented ||
        timer !== undefined
      )
        return;
      timer = window.setTimeout(() => {
        if (
          !element.contains(document.activeElement) ||
          document.documentElement.dataset.shortcutCapture === "true"
        )
          return;
        const hints = new Map<HubThreadRow, number>();
        visibleRows(element)
          .slice(0, threadSlots.length)
          .forEach((node, index) => {
            const row = rows.get(node)?.row;
            if (row && permit(row)) hints.set(row, index + 1);
          });
        observer.observe(element, { subtree: true, childList: true });
        setShown(hints);
      }, 200);
    };
    const up = (event: KeyboardEvent) => {
      if (event.key === modifier) cancel();
    };
    element.addEventListener("keydown", down);
    element.addEventListener("focusout", cancel);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", cancel);
    return () => {
      release();
      observer.disconnect();
      window.clearTimeout(timer);
      element.removeEventListener("keydown", down);
      element.removeEventListener("focusout", cancel);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", cancel);
    };
  }, [enabled]);
  const hint = (row: HubThreadRow) => {
    const slot = shown?.get(row);
    return slot ? <JumpHint slot={slot} /> : null;
  };
  const menuHint = (label: string) =>
    enabled && label ? <Kbd aria-hidden>{label}</Kbd> : undefined;
  const copy = useShortcutLabel("thread.copyReference");
  const pin = useShortcutLabel("thread.pin");
  const settle = useShortcutLabel("thread.settle");
  return {
    root,
    hint,
    copy: menuHint(copy),
    pin: menuHint(pin),
    settle: menuHint(settle),
  };
}
