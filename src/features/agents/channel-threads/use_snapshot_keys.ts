// T3 Code useSnapShotShortcutRecorder.tsx. MIT © 2026 T3 Tools Inc.
// Match the left and right keys only within the current private draft.
import { useLayoutEffect, useRef, type RefObject } from "react";
import { useSnapShotModifier } from "@/features/settings/snap_shot";

const pairs = {
  shift: ["ShiftLeft", "ShiftRight"],
  control: ["ControlLeft", "ControlRight"],
  option: ["AltLeft", "AltRight"],
  command: ["MetaLeft", "MetaRight"],
};
export function useSnapshotKeys(
  ref: RefObject<HTMLTextAreaElement | null> | undefined,
  scope: string,
  open: () => void,
) {
  const modifier = useSnapShotModifier();
  const latest = useRef(open);
  useLayoutEffect(() => {
    latest.current = open;
  });
  useLayoutEffect(() => {
    if (!scope || !ref || modifier === "off") return;
    const keys = pairs[modifier];
    const held = new Set<string>();
    const clear = () => held.clear();
    const down = (e: KeyboardEvent) => {
      const field = ref.current;
      if (
        !field ||
        e.target !== field ||
        document.activeElement !== field ||
        field.disabled ||
        field.readOnly ||
        e.defaultPrevented ||
        e.isComposing ||
        e.keyCode === 229 ||
        !keys.includes(e.code) ||
        (modifier !== "shift" && e.shiftKey) ||
        (modifier !== "control" && e.ctrlKey) ||
        (modifier !== "option" && e.altKey) ||
        (modifier !== "command" && e.metaKey) ||
        document.documentElement.dataset.shortcutCapture === "true" ||
        field.closest("[inert],[data-tab-kept],[hidden],[aria-hidden=true]") ||
        document.querySelector(
          "[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-dictating]",
        )
      ) {
        clear();
        return;
      }
      if (e.repeat) return;
      held.add(e.code);
      if (held.size === 2) {
        clear();
        e.preventDefault();
        latest.current();
      }
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", clear, true);
    window.addEventListener("blur", clear, true);
    document.addEventListener("visibilitychange", clear);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", clear, true);
      window.removeEventListener("blur", clear, true);
      document.removeEventListener("visibilitychange", clear);
    };
  }, [ref, scope, modifier]);
}
