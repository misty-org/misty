import { useCallback, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type Ref } from "react";
import { TextInput, type TextInputInstance } from "react-native";
import { useFreshKeyboard } from "./fresh_keyboard";

/**
 * The words around the caret, and what is selected of them. A new `key` is another piece of text. When
 * the selection goes on in another one, `more` says so, and what is typed replaces all of it.
 */
export type Spot = { key: string; text: string; start: number; end: number; more?: boolean };

export type KeyboardHandle = {
  focus: () => void;
  blur: () => void;
  /** Moves the caret with `ask`, which answers with where it went. Keys pressed until then go there too. */
  move: (ask: () => Promise<Spot | undefined>) => Promise<void>;
};

type Typed = { text: string; start: number; end: number };

/** Stands before the words, so a backspace at their start still has something to take away. */
const guard = "\n";
const longestLead = 4000;

type Change = { start: number; end: number; text: string };

/** What turned `before` into `after`. Where the caret ended up tells apart two of the same letter. */
export function changeOf(before: string, after: string, caret?: number): Change {
  let tail = caret === undefined ? -1 : after.length - caret;
  if (tail < 0 || tail > before.length || before.slice(before.length - tail) !== after.slice(after.length - tail)) {
    tail = 0;
    const most = Math.min(before.length, after.length);
    while (tail < most && before[before.length - 1 - tail] === after[after.length - 1 - tail]) tail++;
  }
  const most = Math.min(before.length, after.length) - tail;
  let start = 0;
  while (start < most && before[start] === after[start]) start++;
  // A letter made of two units is changed whole.
  if (start > 0 && /[\uD800-\uDBFF]/.test(after[start - 1] ?? "")) start--;
  return { start, end: before.length - tail, text: after.slice(start, after.length - tail) };
}

const apply = (text: string, { start, end, text: put }: Change) => text.slice(0, start) + put + text.slice(end);
/** How much of `before` a change has to touch to become `after`. */
export const cost = ({ start, end, text }: Change) => end - start + text.length;

/**
 * Brings the phone's keyboard to words that an engine draws. It holds the same words out of sight, so
 * autocorrect, dictation, other languages and emoji work, and passes on each change as one replacement.
 */
export function KeyboardInput({
  ref,
  spot,
  label,
  onReplace,
  onSelect,
  onBack,
  onFocused,
  onWork,
}: {
  ref?: Ref<KeyboardHandle>;
  spot: Spot;
  label: string;
  /** Each answers with where the words are after it. */
  onReplace: (start: number, end: number, text: string) => Promise<Spot | undefined>;
  onSelect: (start: number, end: number) => Promise<Spot | undefined>;
  onBack: () => Promise<Spot | undefined>;
  onFocused?: (on: boolean) => void;
  /** Given what is on its way to the engine, which has to arrive even when this goes away. */
  onWork?: (work: Promise<void>) => unknown;
}) {
  const input = useRef<TextInputInstance>(null);
  const [shown, setShown] = useState(guard + spot.text);
  const heard = useFreshKeyboard(shown);
  const [turn, setTurn] = useState(0);
  const typed = useRef<Typed>({ text: guard + spot.text, start: spot.start + 1, end: spot.end + 1 });
  const engine = useRef(spot);
  /** What the field holds before the engine's words: the guard, and paragraphs written on the way here. */
  const lead = useRef(guard);
  const busy = useRef(false);
  /** Where the caret was just put. The keyboard reports other places on the way there. */
  const settling = useRef<{ start: number; end: number; until: number }>(undefined);
  /** Words the engine just put in place of others. The keyboard may still be adding to the old ones. */
  const swapped = useRef<{ from: string; to: string }>(undefined);
  const acts = useRef({ onReplace, onSelect, onBack, onWork });
  useEffect(() => {
    acts.current = { onReplace, onSelect, onBack, onWork };
  });

  /** Shows the keyboard other words. */
  const put = useCallback((now: Typed) => {
    typed.current = now;
    settling.current = { start: now.start, end: now.end, until: Date.now() + 250 };
    setShown(now.text);
    setTurn((count) => count + 1);
  }, []);
  /** Takes the engine's words. What was typed since `seen` was sent goes on from its caret. */
  const adopt = useCallback(
    (next: Spot, seen: Typed = typed.current) => {
      engine.current = next;
      const before = seen.text.length - next.text.length;
      if (
        before > 0 &&
        before < longestLead &&
        seen.text[before - 1] === guard &&
        seen.text.endsWith(next.text) &&
        seen.start === before + next.start &&
        seen.end === before + next.end
      ) {
        // The field already ends with these words, as after a new line. Changing it would lose keys on their way.
        lead.current = seen.text.slice(0, before);
        return;
      }
      lead.current = guard;
      const { text, start, end } = typed.current;
      const late = text === seen.text ? "" : changeOf(seen.text, text).text;
      const words = apply(next.text, { start: next.start, end: next.end, text: late || next.text.slice(next.start, next.end) });
      const now = {
        text: guard + words,
        start: next.start + 1 + late.length,
        end: (late ? next.start + late.length : next.end) + 1,
      };
      if (now.text === text && now.start === start && now.end === end) return;
      if (now.text !== text) swapped.current = { from: text, to: now.text };
      put(now);
    },
    [put],
  );
  /** Puts the field's caret where writing goes on. iOS has it behind the words at first. */
  const place = useCallback(() => {
    const { start, end } = typed.current;
    settling.current = { start, end, until: Date.now() + 250 };
    input.current?.setSelection(start, end);
  }, []);
  // The words are in the field by now, so the caret has somewhere to go.
  useLayoutEffect(place, [place, turn]);

  const send = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    try {
      // A change of words and the caret it leaves arrive one after the other.
      await new Promise((resolve) => setTimeout(resolve, 0));
      for (;;) {
        const now = typed.current;
        const { text, start, end, more } = engine.current;
        let next: Spot | undefined;
        const ahead = lead.current.length;
        if (!now.text.startsWith(lead.current)) {
          const change = changeOf(lead.current + text, now.text);
          next =
            change.end <= ahead && !change.text
              ? await acts.current.onBack()
              : await acts.current.onReplace(0, Math.max(0, change.end - ahead), change.text);
        } else {
          const words = now.text.slice(ahead);
          const from = Math.max(0, now.start - ahead);
          const to = Math.max(0, now.end - ahead);
          if (words !== text) {
            const behind = text.slice(end);
            // Letters that the selected words share with the typed ones are part of what was typed.
            const change = more && words.endsWith(behind) ? { start: 0, end, text: words.slice(0, words.length - behind.length) } : changeOf(text, words, to);
            next = await acts.current.onReplace(change.start, change.end, change.text);
            if (next && next.text === words && next.key === engine.current.key) {
              engine.current = next;
              continue;
            }
          } else if (from !== start || to !== end) {
            next = await acts.current.onSelect(from, to);
            // The engine may not stop where the keyboard did, such as inside a letter.
            engine.current = { ...(next ?? engine.current), start: from, end: to };
            continue;
          } else return;
        }
        // The engine has other words now, such as the next paragraph.
        adopt(next ?? engine.current, now);
      }
    } finally {
      busy.current = false;
    }
  }, [adopt]);
  const work = useCallback(() => {
    const sent = send();
    acts.current.onWork?.(sent);
    return sent;
  }, [send]);

  useImperativeHandle(
    ref,
    () => ({
      focus: () => {
        if (!input.current?.isFocused()) place();
        input.current?.focus();
      },
      blur: () => input.current?.blur(),
      move: async (ask) => {
        // What was typed before belongs where it was typed.
        while (busy.current) await new Promise((resolve) => setTimeout(resolve, 8));
        busy.current = true;
        const seen = typed.current;
        try {
          const next = await ask();
          if (next) adopt(next, seen);
        } finally {
          busy.current = false;
          void work();
        }
      },
    }),
    [adopt, place, work],
  );

  const { key, text, start, end, more } = spot;
  useEffect(() => {
    if (!busy.current) adopt({ key, text, start, end, more });
  }, [adopt, end, key, more, start, text]);

  return (
    <TextInput
      ref={input}
      multiline
      scrollEnabled={false}
      caretHidden
      value={shown}
      accessibilityLabel={label}
      importantForAutofill="no"
      disableFullscreenUI
      onChange={({ nativeEvent: { text: value, selection: at } }) => {
        heard(value);
        const old = swapped.current;
        const late = old && changeOf(old.from, value);
        if (old && late && cost(late) < cost(changeOf(old.to, value))) {
          // Typed before the new words arrived, so it belongs at their caret.
          const { start, end } = typed.current;
          const from = late.text ? start : Math.max(0, start - (late.end - late.start));
          const text = apply(typed.current.text, { start: from, end, text: late.text });
          swapped.current = { from: value, to: text };
          put({ text, start: from + late.text.length, end: from + late.text.length });
        } else {
          swapped.current = undefined;
          settling.current = undefined;
          // Android tells the caret with it, and iOS a moment later. Until then it is where the change ends.
          const change = changeOf(typed.current.text, value, at?.end);
          const caret = at?.end ?? change.start + change.text.length;
          typed.current = { text: value, start: caret, end: caret };
          setShown(value);
        }
        void work();
      }}
      onSelectionChange={({ nativeEvent: { selection } }) => {
        const wanted = settling.current;
        if (wanted && Date.now() < wanted.until) {
          if (selection.start === wanted.start && selection.end === wanted.end) settling.current = undefined;
          return;
        }
        typed.current = { ...typed.current, start: selection.start, end: selection.end };
        void work();
      }}
      onFocus={() => {
        place();
        onFocused?.(true);
      }}
      onBlur={() => onFocused?.(false)}
      style={{ position: "absolute", left: 0, right: 0, bottom: 0, height: 24, fontSize: 16, opacity: 0 }}
      pointerEvents="none"
    />
  );
}
