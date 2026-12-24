import type { Held } from "@misty/work/keys/held_keys";
import { agentChanged, reviewEdited, useAgentReviewStore } from "@misty/work/project/agent_review_store";
import { mayAskModel } from "@misty/work/project/editor_ai";
import type { LspLanguage } from "@misty/work/project/editor_lsp_types";
import type { CodeFileEdit, CodePlace } from "@misty/work/project/lsp_replies";
import { diskPathOf } from "@misty/work/project/remote_folder";
import { useEffect, useImperativeHandle, useRef, useState, type Ref } from "react";
import { useColorScheme, useWindowDimensions } from "react-native";
import { reasonOf } from "@/model/reason";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/shell/PackedPage";
import page from "../../assets/code/code.html";
import type { CodeAction, CodePage, CodeSelection, CodeTold } from "../../../packages/code/src/bridge";
import { hearServer, sayToServer } from "./code_help";
import { documents, useDocuments } from "./documents";
import { askModel, lookForKey, useEditorAi } from "./editor_ai";

type Direct = "undo" | "redo" | "indent" | "type" | "find" | "step" | "hold" | "key" | "paste" | "focus" | "show" | "rename" | "stepReview" | "selected" | "saved" | "stopRewriting";

export type DocumentEditorHandle = Pick<CodePage, Direct> & {
  act(action: CodeAction): void;
  /** Has the model change what `selected("rewrite")` marked. */
  rewrite(instruction: string): void;
  /** Ends once everything typed is in the shared document. */
  flush(): Promise<void>;
};
export type EditorState = { canUndo: boolean; canRedo: boolean };
export type FoundState = { at: number; of: number; more: boolean };
export type AskedOfApp = Extract<CodeTold, { type: "asked" }>["to"];

/** How long the page may take to answer before what is known is used. */
const answerWithin = 1500;

/** An open file in the desktop's own editor, on a page packed into the app. What is typed goes into the shared document. */
export function DocumentEditor({
  ref,
  path,
  line,
  editing,
  wrap,
  help,
  onState,
  onFound,
  onHeld,
  onAsked,
  onCopied,
  onPlaces,
  onDescribed,
  onRenaming,
  onRenamed,
  onFormatted,
  onSelected,
  onRewritten,
  onTrouble,
  onProblem,
}: {
  ref: Ref<DocumentEditorHandle>;
  /** The open document. */
  path: string;
  line?: number;
  editing: boolean;
  wrap: boolean;
  /** Set while its language server runs. */
  help?: LspLanguage;
  onState: (state: EditorState) => void;
  onFound: (found: FoundState) => void;
  /** What is still held on the key bar after a key. */
  onHeld: (held: Held) => void;
  /** A shortcut asked for something the page can't do. */
  onAsked: (to: AskedOfApp) => void;
  onCopied: (text: string) => void;
  onPlaces: (of: "definition" | "references", places: CodePlace[]) => void;
  onDescribed: (text: string) => void;
  onRenaming: (name: string) => void;
  onRenamed: (name: string, files: CodeFileEdit[]) => void;
  onFormatted: (changed: boolean) => void;
  onSelected: (selection: CodeSelection, what: "rewrite" | "ask") => void;
  /** The model's change is in the file, or why it isn't. */
  onRewritten: (problem?: string) => void;
  /** Something the person asked for didn't work. */
  onTrouble: (problem: string) => void;
  /** The file can't be shown. */
  onProblem: (error: Error) => void;
}) {
  const dark = useColorScheme() !== "light";
  const colors = useAppColors();
  const size = Math.round(13 * useWindowDimensions().fontScale * 2) / 2;
  const web = useRef<PackedPageHandle>(null);
  const [shown, setShown] = useState(false);
  const text = useDocuments((state) => state.documents.get(path)?.text);
  const folder = useDocuments((state) => state.documents.get(path)?.folder);
  const relative = useDocuments((state) => state.documents.get(path)?.relative);
  const review = useAgentReviewStore((state) => state.reviews.get(path));
  /** The text the page goes on from, and how many the app has sent. */
  const sent = useRef({ turn: 0, text: "" });
  const compared = useRef<{ turn: number; base?: string }>({ turn: 0 });
  const asked = useRef({ last: 0, waiting: new Map<number, () => void>() });
  const questions = useRef(new Map<number, AbortController>());
  const suggests = useEditorAi(({ hasKey, settings }) => (relative && mayAskModel("autocomplete", Boolean(hasKey), relative, settings) ? settings.autocompleteModel : undefined));
  const run = (what: keyof CodePage, ...values: unknown[]) => web.current?.run(what, ...values);

  useImperativeHandle(ref, () => {
    const direct =
      <What extends Direct>(what: What) =>
      (...values: Parameters<CodePage[What]>) =>
        run(what, ...values);
    return {
      undo: direct("undo"),
      redo: direct("redo"),
      indent: direct("indent"),
      type: direct("type"),
      find: direct("find"),
      step: direct("step"),
      hold: direct("hold"),
      key: direct("key"),
      paste: direct("paste"),
      focus: direct("focus"),
      show: direct("show"),
      rename: direct("rename"),
      stepReview: direct("stepReview"),
      selected: direct("selected"),
      saved: direct("saved"),
      stopRewriting: direct("stopRewriting"),
      act: (action) => run("act", action),
      rewrite: (instruction) => run("rewrite", instruction, useEditorAi.getState().settings.inlineEditModel, documents.get(path)?.relative ?? ""),
      flush: () =>
        new Promise<void>((resolve) => {
          const id = ++asked.current.last;
          const timer = setTimeout(() => done(), answerWithin);
          const done = () => {
            clearTimeout(timer);
            asked.current.waiting.delete(id);
            resolve();
          };
          asked.current.waiting.set(id, done);
          run("tell", id);
        }),
    };
  }, [path]);

  useEffect(() => void lookForKey().catch(() => undefined), []);
  // Closing the file ends the questions about it.
  useEffect(() => {
    const sent = questions.current;
    return () => {
      for (const question of sent.values()) question.abort();
    };
  }, []);
  useEffect(() => {
    if (shown) run("suggest", editing && suggests ? { filePath: relative, model: suggests } : null);
  }, [editing, relative, shown, suggests]);
  useEffect(() => {
    if (shown) run("look", dark, colors, size);
  }, [colors, dark, shown, size]);
  useEffect(() => {
    if (shown) run("edit", editing);
  }, [editing, shown]);
  useEffect(() => {
    if (shown) run("wrap", wrap);
  }, [shown, wrap]);
  useEffect(() => {
    if (shown && line) run("show", line);
  }, [line, shown]);

  // The comparison goes first, so that an edit by a model is already up for review when its text arrives.
  const base = review && review.text !== null ? (review.base ?? "") : undefined;
  const whole = review?.base === null;
  useEffect(() => {
    if (!shown || compared.current.base === base) return;
    compared.current = { turn: compared.current.turn + 1, base };
    run("review", base === undefined ? null : { turn: compared.current.turn, original: base, whole });
  }, [base, shown, whole]);
  useEffect(() => {
    if (!shown || text === undefined || text === sent.current.text) return;
    const before = sent.current.text;
    sent.current = { turn: sent.current.turn + 1, text };
    run("take", sent.current.turn, before, text);
  }, [shown, text]);

  useEffect(() => {
    if (!shown || !folder || !relative || !help) return;
    const stop = hearServer(folder, help, (payload) => run("heard", [payload]));
    run("help", { root: diskPathOf(folder), relative, language: help });
    return () => {
      run("help", null);
      stop();
    };
  }, [folder, help, relative, shown]);

  const typed = (now: string) => {
    sent.current.text = now;
    documents.edit(path, now);
  };
  const hear = (told: CodeTold) => {
    switch (told.type) {
      case "ready": {
        const now = documents.get(path)?.text ?? "";
        sent.current = { turn: sent.current.turn + 1, text: now };
        compared.current = { turn: compared.current.turn };
        return run("open", { name: relative ?? "", text: now, turn: sent.current.turn, line, dark, colors, size, wrap });
      }
      case "opened":
        return setShown(true);
      case "failed":
        return onProblem(new Error(told.problem));
      case "changed":
        return onState(told);
      case "text":
        // One about an older text is said again once the page has the newer one.
        if (told.of === sent.current.turn) typed(told.text);
        if (told.asked !== undefined) asked.current.waiting.get(told.asked)?.();
        return;
      case "met":
        if (told.of !== sent.current.turn) return;
        typed(told.text);
        return documents.meet(path);
      case "reviewed":
        if (told.of === compared.current.turn) {
          if (!whole) compared.current.base = told.base;
          reviewEdited(path, told.base, told.text, told.changes);
        }
        return typed(told.text);
      case "undone":
        return void documents.undoChange(path, told.before, told.after).catch((error: unknown) => onTrouble(reasonOf(error)));
      case "rewritten":
        agentChanged(path, told.before, told.after, { askedIn: folder });
        documents.edit(path, told.after);
        return onRewritten();
      case "question": {
        const stop = new AbortController();
        questions.current.set(told.id, stop);
        const answered = (answer: unknown, problem: string | null) => {
          // Nobody waits for an answer that was given up.
          if (questions.current.delete(told.id)) run("answered", told.id, answer, problem);
        };
        return void (async () => askModel(told.question, stop.signal))().then(
          (answer) => answered(answer, null),
          (error: unknown) => answered(null, reasonOf(error)),
        );
      }
      case "dropped":
        questions.current.get(told.id)?.abort();
        return void questions.current.delete(told.id);
      case "help":
        if (!folder || !help) return run("delivered", told.id, "Code help stopped.");
        return void sayToServer(folder, help, told.messages).then(
          () => run("delivered", told.id, null),
          (error: unknown) => run("delivered", told.id, reasonOf(error)),
        );
      case "typing":
        return web.current?.type();
      case "found":
        return onFound(told);
      case "held":
        return onHeld(told.held);
      case "asked":
        return onAsked(told.to);
      case "copied":
        return onCopied(told.text);
      case "places":
        return onPlaces(told.of, told.places);
      case "described":
        return onDescribed(told.text);
      case "renaming":
        return onRenaming(told.name);
      case "renamed":
        return onRenamed(told.name, told.files);
      case "formatted":
        return onFormatted(told.changed);
      case "selected":
        return onSelected(told.selection, told.for);
      case "rewriteFailed":
        return onRewritten(told.problem);
      case "trouble":
        return onTrouble(told.problem);
    }
  };
  return (
    <PackedPage<CodeTold>
      ref={web}
      page={page}
      shown={shown}
      onHear={hear}
      onEnded={() => {
        setShown(false);
        for (const done of [...asked.current.waiting.values()]) done();
        for (const question of questions.current.values()) question.abort();
        questions.current.clear();
        onRewritten("The editor was reloaded, so nothing was changed. Try again.");
        onHeld({});
      }}
      onProblem={onProblem}
    />
  );
}
