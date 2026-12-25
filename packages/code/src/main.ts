import "./page.css";
import { indentLess, indentMore, redo, redoDepth, undo, undoDepth } from "@codemirror/commands";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { findNext, findPrevious, search } from "@codemirror/search";
import { Compartment, EditorSelection, EditorState, Prec } from "@codemirror/state";
import { EditorView, type ViewUpdate } from "@codemirror/view";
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
import { editBetween } from "@misty/work/files/workspace_files";
import { mergeTextThreeWay } from "@misty/work/project/three_way_merge";
import type { CodeOpening, CodePage, CodeTold } from "./bridge";

const web = window as typeof window & {
  ReactNativeWebView?: { postMessage(message: string): void };
  misty: CodePage;
};
const tell = (told: CodeTold) => web.ReactNativeWebView?.postMessage(JSON.stringify(told));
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

let view: EditorView | undefined;
let editing = false;
/** The app's latest text that this one goes on from. */
let turn = 0;
/** What the app knows of the text. */
let known = "";
let last = "";
let pause = 0;

const appearanceOf = (dark: boolean) =>
  getDefaultExtensions({ theme: dark ? "dark" : "light", basicSetup: BASIC_SETUP });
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

const apple = /Mac|iPhone|iPad/.test(navigator.platform);

/** On a real keyboard, saving and finding are the app's own. */
const appShortcuts = Prec.highest(
  EditorView.domEventHandlers({
    keydown(event) {
      const { metaKey, ctrlKey, altKey, shiftKey, key } = event;
      const main = apple ? metaKey && !ctrlKey : ctrlKey && !metaKey;
      if (!main || altKey || shiftKey || (key !== "s" && key !== "f")) return false;
      event.preventDefault();
      tell({ type: "asked", to: key === "s" ? "save" : "find" });
      return true;
    },
  }),
);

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
        appShortcuts,
        spacesStay,
        EditorView.editorAttributes.compute(["selection"], (state) => ({
          class: state.selection.main.empty ? "" : "has-selection",
        })),
        PANEL_THEME,
        fileIndentation(name),
        writing.of(writingOf(false)),
        wrap ? EditorView.lineWrapping : [],
        appearance.of(appearanceOf(dark)),
        language.of([]),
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

function show(line: number) {
  if (!view) return;
  const { doc } = view.state;
  const found = doc.line(Math.min(Math.max(1, line), doc.lines));
  const at = found.from;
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
  undo: () => void (view && undo(view)),
  redo: () => void (view && redo(view)),
  indent: (less) => void (view && (less ? indentLess : indentMore)(view)),
  type(text) {
    if (!view || !editing) return;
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
};
tell({ type: "ready" });
