import "./page.css";
import { indentLess, indentMore, redo, redoDepth, undo, undoDepth } from "@codemirror/commands";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { findNext, findPrevious, search } from "@codemirror/search";
import { ChangeSet, Compartment, EditorSelection, EditorState, Prec, Transaction, type Text } from "@codemirror/state";
import { EditorView, type ViewUpdate } from "@codemirror/view";
import { getDefaultExtensions } from "@uiw/react-codemirror";
import { BASIC_SETUP, PANEL_THEME } from "@/features/agents/context-panel/editor/editor_pane_setup";
import {
  clearEditorSearchQuery,
  createHiddenEditorSearchPanel,
  createEditorSearchQuery,
  dispatchEditorSearchQuery,
  editorSearchMatchInfo,
  selectEditorSearchMatchFromCursor,
} from "@/features/agents/context-panel/editor/editor_search";
import { editBetween, type TextEdit } from "@misty/work/files/workspace_files";
import type { CodeOpening, CodePage, CodeTold } from "./bridge";

const web = window as typeof window & {
  ReactNativeWebView?: { postMessage(message: string): void };
  misty: CodePage;
};
const tell = (told: CodeTold) => web.ReactNativeWebView?.postMessage(JSON.stringify(told));
const page = document.documentElement;
const pairs: Record<string, string> = { "(": ")", "[": "]", "{": "}", '"': '"', "'": "'", "`": "`" };

const language = new Compartment();
const appearance = new Compartment();
const writing = new Compartment();

let view: EditorView | undefined;
let editing = false;
/** The text as the computer has it, and what was changed in it since. */
let base: Text;
let changes: ChangeSet;
/** A save that hasn't been answered: the text it sent, and what was changed after it. */
let sent: { text: Text; after: ChangeSet } | undefined;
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

function report(state: EditorState) {
  const told: CodeTold = {
    type: "changed",
    dirty: !state.doc.eq(base),
    canUndo: undoDepth(state) > 0,
    canRedo: redoDepth(state) > 0,
  };
  const said = JSON.stringify(told);
  if (said !== last) tell(told);
  last = said;
}

function follow(update: ViewUpdate) {
  if (!update.docChanged) return;
  changes = changes.compose(update.changes);
  if (sent) sent.after = sent.after.compose(update.changes);
  report(update.state);
  window.clearTimeout(pause);
  pause = window.setTimeout(() => {
    if (view && !view.state.doc.eq(base)) tell({ type: "draft", text: view.state.doc.sliceString(0) });
  }, 400);
}

function settle(text: Text, since: ChangeSet) {
  base = text;
  changes = since;
  if (view) report(view.state);
}

const changesFrom = (text: string, next: string) =>
  editBetween(text, next).map(({ at, remove, insert }) => ({ from: at, to: at + remove, insert }));

function open({ name, text, draft, line, dark, colors, size }: CodeOpening) {
  if (view) return;
  look(dark, colors, size);
  view = new EditorView({
    parent: document.getElementById("root")!,
    state: EditorState.create({
      doc: text,
      extensions: [
        Prec.highest(EditorView.contentAttributes.of({ autocapitalize: "off", autocorrect: "off", spellcheck: "false", "aria-label": name })),
        PANEL_THEME,
        writing.of(writingOf(false)),
        appearance.of(appearanceOf(dark)),
        language.of([]),
        search({ createPanel: createHiddenEditorSearchPanel }),
        EditorView.updateListener.of(follow),
      ],
    }),
  });
  base = view.state.doc;
  changes = ChangeSet.empty(base.length);
  if (line) {
    const at = base.line(Math.min(Math.max(1, line), base.lines)).from;
    view.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: "center" }) });
  }
  if (draft !== undefined)
    view.dispatch({ changes: changesFrom(text, draft) });
  void LanguageDescription.matchFilename(languages, name)
    ?.load()
    .then((support) => view?.dispatch({ effects: language.reconfigure(support) }))
    .catch(() => undefined);
  tell({ type: "opened" });
}

let words = "";
const query = () => createEditorSearchQuery({ search: words, caseSensitive: false, regexp: false, wholeWord: false });
function found() {
  if (!view) return;
  const { index, total, truncated } = words ? editorSearchMatchInfo(view.state, query()) : { index: 0, total: 0, truncated: false };
  tell({ type: "found", at: index, of: total, more: truncated });
}

web.misty = {
  open(opening) {
    try {
      open(opening);
    } catch (problem) {
      tell({ type: "failed", problem: problem instanceof Error ? problem.message : "This file couldn't be opened." });
    }
  },
  look,
  edit(on) {
    editing = on;
    view?.dispatch({ effects: writing.reconfigure(writingOf(on)) });
    if (on) view?.focus();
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
          range: EditorSelection.range(range.from + text.length, range.from + text.length + inside.length),
        };
      }),
      { userEvent: "input.type", scrollIntoView: true },
    );
    view.focus();
  },
  replace(text) {
    if (!view) return;
    sent = undefined;
    // Only what differs, so the caret and the scroll stay.
    view.dispatch({ changes: changesFrom(view.state.doc.sliceString(0), text), annotations: Transaction.addToHistory.of(false) });
    settle(view.state.doc, ChangeSet.empty(view.state.doc.length));
  },
  save() {
    if (!view) return;
    const edits: TextEdit[] = [];
    changes.iterChanges((from, to, _start, _end, inserted) =>
      edits.push({ at: from, remove: to - from, insert: inserted.sliceString(0) }),
    );
    sent = { text: view.state.doc, after: ChangeSet.empty(view.state.doc.length) };
    tell({ type: "edits", edits, text: view.state.doc.sliceString(0) });
  },
  saved(done) {
    const save = sent;
    sent = undefined;
    if (done && save) settle(save.text, save.after);
  },
  find(next) {
    if (!view) return;
    words = next;
    if (words) {
      dispatchEditorSearchQuery(view, { search: words, caseSensitive: false, regexp: false, wholeWord: false });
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
