import { EditBar, EditBarGap, IconButton, KeyboardPage, cn, useThemeColor } from "@misty-ui/mobile";
import {
  Bold,
  Code,
  Heading,
  Italic,
  Link,
  List,
  ListChecks,
  ListOrdered,
  Strikethrough,
  TextQuote,
} from "lucide-react-native";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Platform, TextInput, View, type TextInputInstance } from "react-native";
import { scheduleOnRN, scheduleOnUI } from "react-native-worklets";
import { useEditFrame } from "./frame";
import { useFreshKeyboard } from "./freshKeyboard";
import { changeOf, cost } from "./KeyboardInput";
import { goOn, heading, link, markLines, wrap, type Written } from "./markdown";

/** A pause this long starts a new step to undo. */
const pause = 900;
const steps = 200;
/** How long the keys have to rest before the app changes what was typed. iOS loses keys that arrive during such a change. */
const rest = 60;
/** What iOS types in place of a programmer's quotes and dashes. */
const plain: Record<string, string> = {
  "“": '"',
  "”": '"',
  "‘": "'",
  "’": "'",
  "—": "--",
  "…": "...",
};

/** Text as it is written, with its marks. Markdown has a bar for them, and data keeps every character as typed. */
export function TextEditor({
  text,
  markdown,
  prose,
  onChange,
  onDone,
}: {
  text: string;
  markdown: boolean;
  /** Words, not data. */ prose: boolean;
  onChange: (text: string) => void;
  onDone: () => void;
}) {
  const input = useRef<TextInputInstance>(null);
  const [shown, setShown] = useState(text);
  const heardKeys = useFreshKeyboard(shown);
  const [turn, setTurn] = useState(0);
  /** iOS puts the caret behind the text when the keyboard comes. Android has to be told once. */
  const placed = useRef(Platform.OS === "ios");
  const now = useRef<Written>({ text, start: text.length, end: text.length });
  const [past, setPast] = useState<{ back: Written[]; on: Written[] }>({ back: [], on: [] });
  const last = useRef(0);
  /** Changes the app still has to make: the next mark of a list, a straight quote. In order of place. */
  const owed = useRef<{ start: number; end: number; text: string }[]>([]);
  /** The last of them, in case a key came first and iOS kept its own words. */
  const made = useRef<{
    from: Written;
    to: string;
    changes: { start: number; end: number; text: string }[];
  }>(undefined);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const selection = useThemeColor("cream-bright");

  /** Keeps `before` as a step to go back to, unless it belongs to the one before it. */
  const remember = (before: Written, own: boolean) => {
    const time = Date.now();
    const joins = !own && time - last.current < pause;
    last.current = own ? 0 : time;
    setPast(({ back }) => ({
      back: joins && back.length ? back : [...back.slice(-steps), before],
      on: [],
    }));
  };
  const put = (next: Written) => {
    now.current = next;
    setShown(next.text);
    setTurn((count) => count + 1);
    onChange(next.text);
  };
  useLayoutEffect(() => {
    if (turn) input.current?.setSelection(now.current.start, now.current.end);
  }, [turn]);
  const settle = () => {
    clearTimeout(timer.current);
    if (!owed.current.length) return;
    let { text, start, end } = now.current;
    const changes = owed.current;
    const from = now.current;
    for (const { start: at, end: to, text: words } of changes.toReversed()) {
      const grown = words.length - (to - at);
      text = text.slice(0, at) + words + text.slice(to);
      if (start >= to) start += grown;
      if (end >= to) end += grown;
    }
    owed.current = [];
    put({ text, start, end });
    made.current = { from, to: text, changes };
  };
  /** Goes to iOS and back first. If it was busy, keys that waited arrive before the answer and start the wait again. */
  const heard = (text: string) => {
    if (text === now.current.text) settle();
  };
  const ask = () => {
    const { text } = now.current;
    scheduleOnUI(() => {
      requestAnimationFrame(() => requestAnimationFrame(() => scheduleOnRN(heard, text)));
    });
  };
  const change = (make: (written: Written) => Written) => {
    settle();
    const next = make(now.current);
    remember(now.current, true);
    put(next);
  };
  const history = (from: "back" | "on") => {
    settle();
    const to = past[from].at(-1);
    if (!to) return;
    const here = now.current;
    last.current = 0;
    setPast(
      from === "back"
        ? { back: past.back.slice(0, -1), on: [...past.on, here] }
        : { back: [...past.back, here], on: past.on.slice(0, -1) },
    );
    put(to);
  };
  useEditFrame(true, {
    canUndo: past.back.length > 0,
    canRedo: past.on.length > 0,
    undo: () => history("back"),
    redo: () => history("on"),
    done: () => (settle(), onDone()),
  });

  const typed = (value: string, at?: number) => {
    heardKeys(value);
    // iOS reports a new line twice.
    if (value === now.current.text) return;
    const late = made.current;
    if (
      late &&
      now.current.text === late.to &&
      cost(changeOf(late.from.text, value)) < cost(changeOf(late.to, value))
    ) {
      now.current = late.from;
      owed.current = late.changes;
    }
    made.current = undefined;
    const before = now.current;
    const { start, text: added } = changeOf(before.text, value, at);
    const caret = start + added.length;
    remember(before, false);
    now.current = { text: value, start: caret, end: caret };
    // What was typed before a change that is still owed moves its place, so that change is let go.
    owed.current = owed.current.filter((change) => change.end <= start);
    const straight = prose ? undefined : plain[added];
    if (straight !== undefined) owed.current.push({ start, end: caret, text: straight });
    const next = markdown && added === "\n" ? goOn(now.current) : undefined;
    if (next) owed.current.push(changeOf(value, next.text, next.start));
    clearTimeout(timer.current);
    if (owed.current.length) timer.current = setTimeout(ask, rest);
    setShown(value);
    onChange(value);
  };
  return (
    <KeyboardPage
      foot={
        markdown ? (
          <View className="border-t-[0.5px] border-charcoal-border pt-1">
            <EditBar label="Formatting">
              <IconButton label="Heading" icon={Heading} onPress={() => change(heading)} />
              <IconButton
                label="Bold"
                icon={Bold}
                onPress={() => change((written) => wrap(written, "**"))}
              />
              <IconButton
                label="Italic"
                icon={Italic}
                onPress={() => change((written) => wrap(written, "_"))}
              />
              <IconButton
                label="Strikethrough"
                icon={Strikethrough}
                onPress={() => change((written) => wrap(written, "~~"))}
              />
              <IconButton
                label="Code"
                icon={Code}
                onPress={() => change((written) => wrap(written, "`"))}
              />
              <EditBarGap />
              <IconButton
                label="Bullets"
                icon={List}
                onPress={() => change((written) => markLines(written, "bullet"))}
              />
              <IconButton
                label="Numbers"
                icon={ListOrdered}
                onPress={() => change((written) => markLines(written, "number"))}
              />
              <IconButton
                label="Checklist"
                icon={ListChecks}
                onPress={() => change((written) => markLines(written, "check"))}
              />
              <IconButton
                label="Quote"
                icon={TextQuote}
                onPress={() => change((written) => markLines(written, "quote"))}
              />
              <EditBarGap />
              <IconButton
                label="Link"
                icon={Link}
                onPress={() => change((written) => link(written))}
              />
            </EditBar>
          </View>
        ) : undefined
      }
    >
      <TextInput
        ref={input}
        multiline
        autoFocus
        value={shown}
        accessibilityLabel="Text"
        selectionColor={selection}
        autoCorrect={prose}
        spellCheck={prose}
        autoCapitalize={prose ? "sentences" : "none"}
        textAlignVertical="top"
        onChange={({ nativeEvent: { text: value, selection: at } }) => typed(value, at?.end)}
        onFocus={() => {
          if (!placed.current) input.current?.setSelection(now.current.start, now.current.end);
          placed.current = true;
        }}
        onSelectionChange={({ nativeEvent: { selection: at } }) => {
          now.current = { ...now.current, start: at.start, end: at.end };
        }}
        className={cn(
          "flex-1 px-4 pt-4 pb-4 text-cream",
          prose ? "font-sans text-[16px]" : "font-mono text-[13px]",
        )}
      />
    </KeyboardPage>
  );
}
