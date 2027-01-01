import { useEffect, useImperativeHandle, useRef, useState, type Ref } from "react";
import { useColorScheme, useWindowDimensions } from "react-native";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/app/shell/PackedPage";
import page from "../../../../assets/code/code.html";
import type { CodePage, CodeTold } from "../../../../web/code/src/bridge";

export type CodeEditorHandle = Pick<CodePage, "undo" | "redo" | "indent" | "type" | "find" | "step"> & {
  /** What the file says now, with everything typed. */
  read(): Promise<string>;
  /** Shows other text. */
  replace(text: string): void;
};
export type EditorState = { canUndo: boolean; canRedo: boolean };
export type FoundState = { at: number; of: number; more: boolean };

/** How long the page may take to answer before what is known is used. */
const answerWithin = 1500;

/** A file's text with its colors, in the desktop's own editor on a page packed into the app. */
export function CodeEditor({
  ref,
  name,
  text,
  line,
  editing,
  onText,
  onState,
  onFound,
  onAsked,
  onProblem,
}: {
  ref: Ref<CodeEditorHandle>;
  name: string;
  /** The text it opens with. Later text goes in with `replace`. */
  text: string;
  line?: number;
  editing: boolean;
  onText: (text: string) => void;
  onState: (state: EditorState) => void;
  onFound: (found: FoundState) => void;
  /** A shortcut on a real keyboard asked for something the page around it has. */
  onAsked: (to: "save" | "find") => void;
  onProblem: (error: Error) => void;
}) {
  const dark = useColorScheme() !== "light";
  const colors = useAppColors();
  const size = Math.round(13 * useWindowDimensions().fontScale * 2) / 2;
  const web = useRef<PackedPageHandle>(null);
  const [shown, setShown] = useState(false);
  /** What the file says as far as is known, also for starting again if iOS ends the page to save memory. `turn` counts the texts the page was given. */
  const now = useRef({ turn: 0, text });
  const asked = useRef({ last: 0, waiting: new Map<number, () => void>() });
  const run = (what: keyof CodePage, ...values: unknown[]) => web.current?.run(what, ...values);

  useImperativeHandle(ref, () => ({
    undo: () => run("undo"),
    redo: () => run("redo"),
    indent: (less) => run("indent", less),
    type: (words) => run("type", words),
    find: (words) => run("find", words),
    step: (direction) => run("step", direction),
    replace: (next) => {
      const { turn, text: before } = now.current;
      now.current = { turn: turn + 1, text: next };
      run("take", turn + 1, before, next);
    },
    read: () =>
      new Promise<string>((resolve) => {
        const id = ++asked.current.last;
        const timer = setTimeout(() => done(), answerWithin);
        const done = () => {
          clearTimeout(timer);
          asked.current.waiting.delete(id);
          resolve(now.current.text);
        };
        asked.current.waiting.set(id, done);
        run("tell", id);
      }),
  }), []);
  useEffect(() => {
    if (shown) run("look", dark, colors, size);
  }, [colors, dark, shown, size]);
  useEffect(() => {
    if (shown) run("edit", editing);
  }, [editing, shown]);

  const typed = (of: number, next: string) => {
    // One about an older text is said again once the page has the newer one.
    if (of !== now.current.turn) return;
    now.current.text = next;
    onText(next);
  };
  return (
    <PackedPage<CodeTold>
      ref={web}
      page={page}
      shown={shown}
      onHear={(told) => {
        switch (told.type) {
          case "ready":
            now.current.turn += 1;
            return run("open", { name, ...now.current, line, dark, colors, size, wrap: true });
          case "opened":
            return setShown(true);
          case "failed":
            return onProblem(new Error(told.problem));
          case "changed":
            return onState(told);
          case "text":
            typed(told.of, told.text);
            return told.asked === undefined ? undefined : asked.current.waiting.get(told.asked)?.();
          case "met":
            return typed(told.of, told.text);
          case "typing":
            return web.current?.type();
          case "found":
            return onFound(told);
          case "asked":
            return onAsked(told.to);
        }
      }}
      onEnded={() => {
        setShown(false);
        for (const done of [...asked.current.waiting.values()]) done();
      }}
      onProblem={onProblem}
    />
  );
}
