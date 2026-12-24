import "./page.css";
import { indentLess, indentMore, redo, redoDepth, undo, undoDepth } from "@codemirror/commands";
import { LanguageDescription, indentUnit } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { findNext, findPrevious, search } from "@codemirror/search";
import { getChunks, goToNextChunk, goToPreviousChunk } from "@codemirror/merge";
import { Compartment, EditorSelection, EditorState, Prec } from "@codemirror/state";
import { EditorView, runScopeHandlers, type ViewUpdate } from "@codemirror/view";
import { ExternalChange, getDefaultExtensions } from "@uiw/react-codemirror";
import {
  BASIC_SETUP,
  PANEL_THEME,
  fileIndentation,
} from "@/features/agents/context-panel/editor/editor_pane_setup";
import {
  clearEditorSearchQuery,
  createHiddenEditorSearchPanel,
  createEditorSearchQuery,
  dispatchEditorSearchQuery,
  editorSearchMatchInfo,
  selectEditorSearchMatchFromCursor,
} from "@/features/agents/context-panel/editor/editor_search";
import {
  agentReviewExtension,
  setReviewedOriginal,
} from "@/features/editor/agent_review_extension";
import { codeHelpKeymap } from "@/features/editor/code_help_commands";
import { inlineEditTarget } from "@/features/editor/inline_edit_target";
import { editBetween } from "@misty/work/files/workspace_files";
import { afterKey, type Held } from "@misty/work/keys/held_keys";
import { mergeTextThreeWay } from "@misty/work/project/three_way_merge";
import { answered, rewriting, selection, suggesting } from "./ai";
import type { CodeOpening, CodePage, CodeReview, CodeTold } from "./bridge";
import { helping } from "./help";
import { tell } from "./tell";

const web = window as typeof window & { misty: CodePage };
const page = document.documentElement;
const pairs: Record<string, string> = {
  "(": ")",
  "[": "]",
  "{": "}",
  '"': '"',
  "'": "'",
  "`": "`",
};

const language = new Compartment();
const appearance = new Compartment();
const writing = new Compartment();
const wrapping = new Compartment();
const reviewing = new Compartment();
const help = new Compartment();
const suggestions = new Compartment();

let view: EditorView | undefined;
let editing = false;
let held: Held = {};
/** The app's latest text that this one goes on from. */
let turn = 0;
/** What the app knows of the text. */
let known = "";
let last = "";
let pause = 0;
let review: CodeReview | undefined;

const appearanceOf = (dark: boolean) =>
  getDefaultExtensions({ theme: dark ? "dark" : "light", basicSetup: BASIC_SETUP });
const wrappingOf = (on: boolean) => (on ? EditorView.lineWrapping : []);
const writingOf = (on: boolean) => [EditorState.readOnly.of(!on), EditorView.editable.of(on)];

function look(dark: boolean, colors: Record<string, string>, size: number) {
  page.style.colorScheme = dark ? "dark" : "light";
  for (const [name, value] of Object.entries(colors)) page.style.setProperty(name, value);
  page.style.setProperty("--text-caption", `${size}px`);
  view?.dispatch({ effects: appearance.reconfigure(appearanceOf(dark)) });
}

function takeTyping() {
  view?.focus();
  tell({ type: "typing" });
}

function report(state: EditorState) {
  const told: CodeTold = {
    type: "changed",
    canUndo: undoDepth(state) > 0,
    canRedo: redoDepth(state) > 0,
  };
  const said = JSON.stringify(told);
  if (said !== last) tell(told);
  last = said;
}

/** Tells the app what the file says, unless it knows. */
function tellText(asked?: number) {
  window.clearTimeout(pause);
  if (!view) return;
  const text = view.state.doc.sliceString(0);
  if (text === known && asked === undefined) return;
  known = text;
  tell({ type: "text", text, of: turn, asked });
}

function follow(update: ViewUpdate) {
  if (!update.docChanged) return;
  report(update.state);
  window.clearTimeout(pause);
  // A long file takes a while to send, so it waits for a longer pause.
  pause = window.setTimeout(tellText, update.state.doc.length > 200_000 ? 500 : 150);
}

const changesFrom = (text: string, next: string) =>
  editBetween(text, next).map(({ at, remove, insert }) => ({ from: at, to: at + remove, insert }));

function take(next: number, before: string, text: string) {
  if (!view || next <= turn) return;
  turn = next;
  const now = view.state.doc.sliceString(0);
  const merged =
    now === before
      ? { kind: "clean" as const, merged: text }
      : mergeTextThreeWay(before, now, text);
  known = text;
  if (merged.kind === "conflict") {
    known = now;
    return tell({ type: "met", text: now, of: turn });
  }
  // Only what differs, so the caret and the scroll stay.
  view.dispatch({ changes: changesFrom(now, merged.merged), annotations: ExternalChange.of(true) });
  tellText();
}

const reviewOf = (shown: CodeReview) =>
  agentReviewExtension({
    original: shown.original,
    whole: shown.whole,
    onEdited(base, text, changes) {
      window.clearTimeout(pause);
      known = text;
      tell({ type: "reviewed", of: review?.turn ?? 0, base, text, changes });
    },
    onUndone: (before, after) => tell({ type: "undone", before, after }),
  });

function showReview(next: CodeReview | null) {
  const before = review;
  review = next ?? undefined;
  if (!view || (!before && !next)) return;
  // The same comparison goes on with another original, which keeps the scroll.
  if (before && next && before.whole === next.whole)
    return setReviewedOriginal(view, next.original);
  view.dispatch({ effects: reviewing.reconfigure(next ? reviewOf(next) : []) });
}

function letGo() {
  const next = afterKey(held);
  if (Object.keys(next).length === Object.keys(held).length) return;
  held = next;
  tell({ type: "held", held });
}

/** Clipboard shortcuts and those the app's own buttons stand for. The rest are in the editor's keymap. */
function appShortcut(view: EditorView, key: string) {
  const { state } = view;
  if (key === "s") tell({ type: "asked", to: "save" });
  else if (key === "f") tell({ type: "asked", to: "find" });
  else if (key === "p") tell({ type: "asked", to: "open" });
  else if (key === "i") tell({ type: "asked", to: "rewrite" });
  else if (key === "v") {
    if (editing) tell({ type: "asked", to: "paste" });
  } else if (key === "c" || key === "x") {
    // With nothing selected it takes the whole line, as on the desktop.
    const lines = state.selection.ranges.every((range) => range.empty);
    const ranges = state.selection.ranges.map((range) => {
      if (!lines) return { from: range.from, to: range.to };
      const line = state.doc.lineAt(range.head);
      return { from: line.from, to: Math.min(line.to + 1, state.doc.length) };
    });
    const text = ranges
      .map(({ from, to }) => state.sliceDoc(from, to))
      .join(lines ? "" : state.lineBreak);
    if (text) tell({ type: "copied", text });
    if (text && key === "x" && editing) {
      const seen = new Set<number>();
      const changes = ranges.filter(({ from }) => !seen.has(from) && seen.add(from));
      view.dispatch({ changes, userEvent: "delete.cut", scrollIntoView: true });
    }
  } else return false;
  return true;
}

const apple = /Mac|iPhone|iPad/.test(navigator.platform);
/** Whether only this system's main modifier is down. */
const mainOnly = ({ meta, ctrl, alt, shift }: Record<"meta" | "ctrl" | "alt" | "shift", unknown>) =>
  Boolean(apple ? meta && !ctrl : ctrl && !meta) && !alt && !shift;

const mainAndShift = ({
  meta,
  ctrl,
  alt,
  shift,
}: Record<"meta" | "ctrl" | "alt" | "shift", unknown>) =>
  Boolean(shift) && mainOnly({ meta, ctrl, alt, shift: false });

function shiftedShortcut(key: string) {
  if (key === "f") tell({ type: "asked", to: "search" });
  else if (key === "l") tell({ type: "asked", to: "ask" });
  else return false;
  return true;
}

/** Presses a key with what is held, through the same keymap a real keyboard uses. */
function press(view: EditorView, name: string) {
  const { meta, ctrl, alt, shift } = held;
  const letter = [...name].length === 1;
  const key = letter && shift ? name.toUpperCase() : name;
  letGo();
  if (mainOnly({ meta, ctrl, alt, shift }) && appShortcut(view, name.toLowerCase())) return;
  if (mainAndShift({ meta, ctrl, alt, shift }) && shiftedShortcut(name.toLowerCase())) return;
  const event = new KeyboardEvent("keydown", {
    key,
    metaKey: Boolean(meta),
    ctrlKey: Boolean(ctrl),
    altKey: Boolean(alt),
    shiftKey: Boolean(shift),
    bubbles: true,
    cancelable: true,
  });
  // A shifted letter is looked up by the key it is on.
  if (/^[a-z0-9]$/i.test(name))
    Object.defineProperty(event, "keyCode", { value: name.toUpperCase().charCodeAt(0) });
  if (runScopeHandlers(view, event, "editor") || !editing) return;
  if (name === "Tab" && shift) indentLess(view);
  else if (name === "Tab" && view.state.selection.ranges.every((range) => range.empty))
    view.dispatch(view.state.replaceSelection(view.state.facet(indentUnit)), {
      userEvent: "input",
      scrollIntoView: true,
    });
  else if (name === "Tab") indentMore(view);
  // Shift, or Option on its own, still types.
  else if (letter && !meta && !ctrl)
    view.dispatch(view.state.replaceSelection(key), {
      userEvent: "input.type",
      scrollIntoView: true,
    });
}

/** iPhones make a full stop of two spaces, which in code are an indentation. The first space stays, and the second follows. */
const spacesStay = EditorView.domEventHandlers({
  beforeinput(event) {
    const { inputType, dataTransfer } = event as InputEvent;
    if (inputType !== "insertReplacementText" || dataTransfer?.getData("text/plain") !== ".")
      return false;
    const [range] = (event as InputEvent).getTargetRanges();
    const replaced = range && range.startContainer === range.endContainer;
    if (!replaced || range.endOffset - range.startOffset !== 1) return false;
    if (!/^\s$/.test(range.startContainer.textContent?.[range.startOffset] ?? "")) return false;
    event.preventDefault();
    // It is still selected for the replacement, and the second would be typed over it.
    document.getSelection()?.collapse(range.endContainer, range.endOffset);
    return true;
  },
});

/** Puts what is held on the bar together with what the phone's own keyboard types. */
const withHeldKeys = [
  Prec.highest(
    EditorView.inputHandler.of((view, _from, _to, text) => {
      if (!Object.keys(held).length || [...text].length !== 1) return false;
      press(view, text);
      return true;
    }),
  ),
  Prec.highest(
    EditorView.domEventHandlers({
      // Before the letter is in the text. Android's keyboards can't be stopped here, so the handler above sees theirs.
      beforeinput(event, view) {
        const { data, inputType, cancelable } = event as InputEvent;
        if (
          !Object.keys(held).length ||
          inputType !== "insertText" ||
          !cancelable ||
          [...(data ?? "")].length !== 1
        )
          return false;
        event.preventDefault();
        press(view, data!);
        return true;
      },
      keydown(event, view) {
        // A real keyboard, whose own copy and paste already work.
        const { metaKey: meta, ctrlKey: ctrl, altKey: alt, shiftKey: shift } = event;
        if (/^[sfpi]$/.test(event.key) && mainOnly({ meta, ctrl, alt, shift })) {
          event.preventDefault();
          return appShortcut(view, event.key);
        }
        if (/^[fl]$/i.test(event.key) && mainAndShift({ meta, ctrl, alt, shift })) {
          event.preventDefault();
          return shiftedShortcut(event.key.toLowerCase());
        }
        if (!Object.keys(held).length || (event.key !== "Enter" && event.key !== "Backspace"))
          return false;
        event.preventDefault();
        press(view, event.key);
        return true;
      },
    }),
  ),
];

/** Puts the caret on the first line in view when it is somewhere else, so that editing starts where the reading was. */
function caretInView(view: EditorView) {
  const { top, bottom } = view.scrollDOM.getBoundingClientRect();
  const at = view.lineBlockAt(view.state.selection.main.head);
  const above = top - view.documentTop;
  if (at.bottom > above && at.top < above + bottom - top) return;
  const first = view.lineBlockAtHeight(above);
  const from = first.top < above && first.to < view.state.doc.length ? first.to + 1 : first.from;
  view.dispatch({ selection: { anchor: from } });
}
// The keyboard takes half of the page, and must not cover the line being written.
let height = 0;
const resized = new ResizeObserver(([entry]) => {
  const shrank = entry.contentRect.height < height;
  height = entry.contentRect.height;
  // Once the editor has measured its new size, or it would scroll for the old one.
  if (shrank)
    window.setTimeout(() => {
      if (view && editing)
        view.dispatch({
          effects: EditorView.scrollIntoView(view.state.selection.main.head, { yMargin: 24 }),
        });
    }, 60);
});

function open({ name, text, turn: first, line, dark, colors, size, wrap }: CodeOpening) {
  if (view) return;
  look(dark, colors, size);
  turn = first;
  known = text;
  view = new EditorView({
    parent: document.getElementById("root")!,
    state: EditorState.create({
      doc: text,
      extensions: [
        Prec.highest(
          EditorView.contentAttributes.of({
            autocapitalize: "off",
            autocorrect: "off",
            spellcheck: "false",
            "aria-label": name,
          }),
        ),
        withHeldKeys,
        spacesStay,
        EditorView.editorAttributes.compute(["selection"], (state) => ({
          class: state.selection.main.empty ? "" : "has-selection",
        })),
        PANEL_THEME,
        fileIndentation(name),
        writing.of(writingOf(false)),
        wrapping.of(wrappingOf(wrap)),
        appearance.of(appearanceOf(dark)),
        language.of([]),
        inlineEditTarget,
        reviewing.of(review ? reviewOf(review) : []),
        help.of([]),
        suggestions.of([]),
        search({ createPanel: createHiddenEditorSearchPanel }),
        EditorView.updateListener.of(follow),
      ],
    }),
  });
  resized.observe(view.scrollDOM);
  if (line) show(line);
  void LanguageDescription.matchFilename(languages, name)
    ?.load()
    .then((support) => view?.dispatch({ effects: language.reconfigure(support) }))
    .catch(() => undefined);
  tell({ type: "opened" });
}

function show(line: number, column = 1) {
  if (!view) return;
  const { doc } = view.state;
  const found = doc.line(Math.min(Math.max(1, line), doc.lines));
  const at = Math.min(found.to, found.from + Math.max(0, column - 1));
  view.dispatch({
    selection: { anchor: at },
    effects: EditorView.scrollIntoView(at, { y: "center" }),
  });
}

let words = "";
const query = () =>
  createEditorSearchQuery({ search: words, caseSensitive: false, regexp: false, wholeWord: false });
function found() {
  if (!view) return;
  const { index, total, truncated } = words
    ? editorSearchMatchInfo(view.state, query())
    : { index: 0, total: 0, truncated: false };
  tell({ type: "found", at: index, of: total, more: truncated });
}

web.misty = {
  open(opening) {
    try {
      open(opening);
    } catch (problem) {
      tell({
        type: "failed",
        problem: problem instanceof Error ? problem.message : "This file couldn't be opened.",
      });
    }
  },
  look,
  edit(on) {
    editing = on;
    view?.dispatch({ effects: writing.reconfigure(writingOf(on)) });
    if (on && view) caretInView(view);
    if (on) takeTyping();
    else view?.contentDOM.blur();
  },
  wrap: (on) => view?.dispatch({ effects: wrapping.reconfigure(wrappingOf(on)) }),
  focus: (on) => (on ? takeTyping() : view?.contentDOM.blur()),
  undo: () => void (view && undo(view)),
  redo: () => void (view && redo(view)),
  indent: (less) => void (view && (less ? indentLess : indentMore)(view)),
  hold(next) {
    held = next;
    if (editing && Object.keys(next).length) takeTyping();
  },
  key: (name) => void (view && press(view, name)),
  paste(text) {
    if (!view || !editing) return;
    view.dispatch(view.state.replaceSelection(text), {
      userEvent: "input.paste",
      scrollIntoView: true,
    });
    view.focus();
  },
  type(text) {
    if (!view || !editing) return;
    if (held.meta || held.ctrl || held.alt) return press(view, text);
    const close = pairs[text] ?? "";
    view.dispatch(
      view.state.changeByRange((range) => {
        const inside = view!.state.sliceDoc(range.from, range.to);
        const insert = text + inside + (inside ? close : "");
        return {
          changes: { from: range.from, to: range.to, insert },
          range: EditorSelection.range(
            range.from + text.length,
            range.from + text.length + inside.length,
          ),
        };
      }),
      { userEvent: "input.type", scrollIntoView: true },
    );
    view.focus();
  },
  take,
  tell: (asked) => tellText(asked),
  show,
  find(next) {
    if (!view) return;
    words = next;
    if (words) {
      dispatchEditorSearchQuery(view, {
        search: words,
        caseSensitive: false,
        regexp: false,
        wholeWord: false,
      });
      selectEditorSearchMatchFromCursor(view, query());
    } else clearEditorSearchQuery(view);
    found();
  },
  step(direction) {
    if (view && words) (direction === "next" ? findNext : findPrevious)(view);
    found();
  },
  help(next) {
    if (!view) return;
    const connected = helping.begin(next);
    view.dispatch({
      effects: help.reconfigure(
        connected ? [connected, codeHelpKeymap((action) => void helping.act(view!, action))] : [],
      ),
    });
  },
  heard: (messages) => helping.heard(messages),
  delivered: (id, problem) => helping.delivered(id, problem),
  saved: () => view && helping.saved(view),
  act: (action) => void (view && helping.act(view, action)),
  rename: (name) => void (view && helping.rename(view, name)),
  review: showReview,
  stepReview: (direction) =>
    void (
      view &&
      getChunks(view.state) &&
      (direction === "next" ? goToNextChunk : goToPreviousChunk)(view)
    ),
  selected: (what) => view && selection(view, what),
  rewrite: (instruction, model, filePath) =>
    void (view && rewriting.start(view, instruction, model, filePath)),
  stopRewriting: () => view && rewriting.stop(view),
  suggest: (next) => view?.dispatch({ effects: suggestions.reconfigure(suggesting(next)) }),
  answered,
};
tell({ type: "ready" });
