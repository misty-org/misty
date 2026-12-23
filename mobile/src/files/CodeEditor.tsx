import type { TextEdit } from "@misty/work/files/workspace_files";
import { useImperativeHandle, useEffect, useRef, useState, type Ref } from "react";
import { useColorScheme, useWindowDimensions } from "react-native";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/shell/PackedPage";
import page from "../../assets/code/code.html";
import type { CodePage, CodeTold } from "../../../packages/code/src/bridge";

export type CodeEditorHandle = Pick<CodePage, "undo" | "redo" | "indent" | "type" | "find" | "step"> & {
  /** Sends what was changed. When `send` fails, the changes stay unsaved. */
  save(send: (edits: TextEdit[], text: string) => Promise<unknown>): Promise<void>;
  /** Shows other text, which counts as saved. */
  replace(text: string): void;
};
export type EditorState = { dirty: boolean; canUndo: boolean; canRedo: boolean };
export type FoundState = { at: number; of: number; more: boolean };

/** A file's text with its colors, in the desktop's own editor on a page packed into the app. */
export function CodeEditor({
  ref,
  name,
  text,
  line,
  editing,
  onState,
  onFound,
  onProblem,
}: {
  ref: Ref<CodeEditorHandle>;
  name: string;
  /** The text it opens with. Later text goes in with `replace`. */
  text: string;
  line?: number;
  editing: boolean;
  onState: (state: EditorState) => void;
  onFound: (found: FoundState) => void;
  onProblem: (error: Error) => void;
}) {
  const dark = useColorScheme() !== "light";
  const colors = useAppColors();
  const size = Math.round(13 * useWindowDimensions().fontScale * 2) / 2;
  const web = useRef<PackedPageHandle>(null);
  const [shown, setShown] = useState(false);
  /** What the page holds, for starting again if iOS ends it to save memory. */
  const base = useRef(text);
  const draft = useRef<string>(undefined);
  const answers = useRef<((told: Extract<CodeTold, { type: "edits" }>) => void)[]>([]);
  const run = (what: keyof CodePage, ...values: unknown[]) => web.current?.run(what, ...values);

  useImperativeHandle(ref, () => {
    const ask = () =>
      new Promise<Extract<CodeTold, { type: "edits" }>>((resolve) => {
        answers.current.push(resolve);
        run("save");
      });
    return {
      undo: () => run("undo"),
      redo: () => run("redo"),
      indent: (less) => run("indent", less),
      type: (words) => run("type", words),
      replace: (next) => {
        base.current = next;
        draft.current = undefined;
        run("replace", next);
      },
      find: (words) => run("find", words),
      step: (direction) => run("step", direction),
      async save(send) {
        const { edits, text: now } = await ask();
        let done = false;
        try {
          await send(edits, now);
          base.current = now;
          draft.current = undefined;
          done = true;
        } finally {
          run("saved", done);
        }
      },
    };
  }, []);
  useEffect(() => {
    if (shown) run("look", dark, colors, size);
  }, [colors, dark, shown, size]);
  useEffect(() => {
    if (shown) run("edit", editing);
  }, [editing, shown]);

  return (
    <PackedPage<CodeTold>
      ref={web}
      page={page}
      shown={shown}
      onHear={(told) => {
        switch (told.type) {
          case "ready":
            return run("open", { name, text: base.current, draft: draft.current, line, dark, colors, size });
          case "opened":
            return setShown(true);
          case "failed":
            return onProblem(new Error(told.problem));
          case "changed":
            if (!told.dirty) draft.current = undefined;
            return onState(told);
          case "draft":
            return void (draft.current = told.text);
          case "edits":
            return answers.current.shift()?.(told);
          case "found":
            return onFound(told);
        }
      }}
      onEnded={() => {
        setShown(false);
        answers.current = [];
      }}
      onProblem={onProblem}
    />
  );
}
