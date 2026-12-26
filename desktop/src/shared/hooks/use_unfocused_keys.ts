import { useEffect, type RefObject } from "react";
import { useStableCallback } from "./use_stable_callback";

/** What a page's keys are read from, whether React or the window passes it on. */
export type KeyPress = Pick<
  KeyboardEvent,
  | "key"
  | "code"
  | "metaKey"
  | "ctrlKey"
  | "altKey"
  | "shiftKey"
  | "defaultPrevented"
  | "preventDefault"
  | "stopPropagation"
> & { target: EventTarget | null };

/** Whether someone can see a page and use it: it isn't kept in the back or under a dialog. */
function inUse(root: HTMLElement | null) {
  const page = root?.checkVisibility ? firstBox(root) : root;
  return Boolean(
    page &&
    (page.checkVisibility?.({ visibilityProperty: true }) ?? true) &&
    !page.closest("[inert], [aria-hidden='true']"),
  );
}

/** The element itself, or the first in it that takes up room when it takes none. */
const firstBox = (root: HTMLElement) =>
  root.checkVisibility() ? root : (root.firstElementChild as HTMLElement | null);

/**
 * Gives a page the keys pressed while nothing has the focus: right after it opens, or once the
 * button that had it is gone. Without this they work only after a press somewhere in the page.
 */
export function useUnfocusedKeys(
  root: RefObject<HTMLElement | null>,
  onKey: (event: KeyPress) => void,
) {
  const press = useStableCallback(onKey);
  useEffect(() => {
    const listen = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.target !== document.body) return;
      if (inUse(root.current)) press(event);
    };
    window.addEventListener("keydown", listen);
    return () => window.removeEventListener("keydown", listen);
  }, [root, press]);
}
