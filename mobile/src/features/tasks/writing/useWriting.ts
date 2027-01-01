import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import type { TextInputInstance } from "react-native";
import { scheduleOnRN, scheduleOnUI } from "react-native-worklets";
import { useFreshKeyboard } from "@/features/library/edit/freshKeyboard";
import { changeOf } from "@/features/library/edit/KeyboardInput";
import { goOn, type Written } from "@/features/library/edit/markdown";

/** How long the keys have to rest before the app changes what was typed. iOS loses keys that arrive during such a change. */
const rest = 60;

/** Keeps track of the caret in a field of Markdown, so tools can change the words around it and lists go on by themselves. */
export function useWriting(value: string, onChange: (value: string) => void, input: RefObject<TextInputInstance | null>) {
  const [caret, setCaret] = useState<Written>({ text: value, start: value.length, end: value.length });
  const [turn, setTurn] = useState(0);
  const now = useRef<Written>({ text: value, start: value.length, end: value.length });
  const tell = useRef(onChange);
  /** What the field told of and hasn’t seen come back. Two keys can come before one is drawn. */
  const told = useRef<string[]>([]);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const heardKeys = useFreshKeyboard(value);
  useEffect(() => {
    tell.current = onChange;
    if (value === now.current.text) told.current = [];
    // Other words than the field told of were put in it, such as another comment's.
    else if (!told.current.includes(value)) now.current = { text: value, start: value.length, end: value.length };
  });
  useEffect(() => () => clearTimeout(timer.current), []);
  useLayoutEffect(() => {
    if (turn) input.current?.setSelection(now.current.start, now.current.end);
  }, [input, turn]);

  const put = (next: Written) => {
    clearTimeout(timer.current);
    now.current = next;
    setCaret(next);
    setTurn((count) => count + 1);
    told.current.push(next.text);
    tell.current(next.text);
  };
  const settle = (text: string) => {
    if (now.current.text !== text) return;
    const next = goOn(now.current);
    if (next) put(next);
  };
  /** Goes to iOS and back first, so keys that waited arrive before the answer. */
  const ask = (text: string) => {
    scheduleOnUI(() => {
      requestAnimationFrame(() => requestAnimationFrame(() => scheduleOnRN(settle, text)));
    });
  };
  return {
    /** The words with what is selected of them. */
    written: caret.text === value ? caret : { text: value, start: value.length, end: value.length },
    change: (make: (written: Written) => Written) => put(make(now.current)),
    typed: (text: string) => {
      heardKeys(text);
      if (text === now.current.text) return;
      const { start, text: added } = changeOf(now.current.text, text);
      const at = start + added.length;
      now.current = { text, start: at, end: at };
      setCaret(now.current);
      clearTimeout(timer.current);
      if (added === "\n") timer.current = setTimeout(() => ask(text), rest);
      told.current.push(text);
      tell.current(text);
    },
    selected: (start: number, end: number) => {
      now.current = { ...now.current, start, end };
      setCaret(now.current);
    },
    focus: () => input.current?.focus(),
  };
}

export type Writing = ReturnType<typeof useWriting>;
