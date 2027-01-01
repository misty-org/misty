import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";

type MessageBox = RefObject<HTMLTextAreaElement | null>;

/** A list over the message box: slash commands, `@` mentions, a Bot's skills. */
export interface ComposerPopupMenu {
  popup: ReactNode;
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
}

/** Combines several menus of one message box into one `popup` + `onKeyDown`. */
export function composeComposerMenus(
  ...menus: readonly (ComposerPopupMenu | undefined)[]
): ComposerPopupMenu {
  const active = menus.find((menu) => Boolean(menu?.popup));
  return {
    popup: active?.popup,
    onKeyDown(event) {
      for (const menu of menus) {
        if (!menu?.popup) continue;
        menu.onKeyDown(event);
        if (event.defaultPrevented) return;
      }
    },
  };
}

/** Draws the menu again when the caret moves to or from a word that opens it, without any typing. */
export function useCaretMoves(
  textareaRef: MessageBox,
  disabled: boolean,
  shownKey: string | null,
  keyAt: (text: string, caret: number) => string | null,
): void {
  const [, setMoves] = useState(0);
  const shown = useRef(shownKey);
  shown.current = shownKey;
  useEffect(() => {
    const box = textareaRef.current;
    if (!box || disabled) return;
    const check = () => {
      if (keyAt(box.value, box.selectionStart ?? box.value.length) !== shown.current)
        setMoves((count) => count + 1);
    };
    const events = ["keyup", "click", "select"] as const;
    for (const event of events) box.addEventListener(event, check);
    return () => {
      for (const event of events) box.removeEventListener(event, check);
    };
  }, [disabled, keyAt, textareaRef]);
}

export function putCaret(textareaRef: MessageBox, at: number) {
  requestAnimationFrame(() => {
    textareaRef.current?.focus();
    textareaRef.current?.setSelectionRange(at, at);
  });
}

const isOff = (item: { disabled?: boolean } | undefined) => Boolean(item?.disabled);

/** Which entry of a menu is picked, and the keys that move, take or close it. */
export function useMenuChoice<Item extends object>({
  items,
  restartOn,
  onChoose,
  onClose,
}: {
  items: readonly Item[];
  /** The first entry is picked again when this changes. */
  restartOn: unknown;
  onChoose: (item: Item) => void;
  onClose: () => void;
}) {
  const [picked, setPicked] = useState(0);
  const first = Math.max(
    0,
    items.findIndex((item) => !isOff(item)),
  );
  const firstNow = useRef(first);
  firstNow.current = first;
  useEffect(() => setPicked(firstNow.current), [restartOn]);
  const index = items.length > 0 ? Math.min(picked, items.length - 1) : 0;

  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLTextAreaElement>) => {
      if (items.length === 0) return;
      const move = (direction: 1 | -1) => (from: number) => {
        for (let step = 1; step <= items.length; step += 1) {
          const next = (from + direction * step + items.length) % items.length;
          if (!isOff(items[next])) return next;
        }
        return from;
      };
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      } else if (event.key === "ArrowDown") {
        event.preventDefault();
        setPicked(move(1));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setPicked(move(-1));
      } else if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
        const item = items[index];
        if (!item || isOff(item)) return;
        event.preventDefault();
        onChoose(item);
      }
    },
    [index, items, onChoose, onClose],
  );

  return { index, pick: setPicked, onKeyDown };
}
