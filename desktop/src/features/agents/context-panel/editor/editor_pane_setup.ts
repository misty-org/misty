import { indentUnit } from "@codemirror/language";
import { Prec } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { indentationOf } from "@misty/work/text/indentation";

/** New lines and Tab go on as the file is written already. Its start is enough to tell. */
export const fileIndentation = (name: string) =>
  indentUnit.compute(["doc"], ({ doc }) =>
    indentationOf(doc.iterLines(1, Math.min(doc.lines, 400) + 1), name),
  );

export const editorFrameClass = [
  "context-editor relative flex min-h-0 min-w-0 flex-1 overflow-clip",
  "[&_.cm-editor]:h-full [&_.cm-theme-dark]:h-full [&_.cm-theme-light]:h-full",
  "[&_.cm-editor]:bg-transparent! [&_.cm-gutters]:bg-transparent!",
].join(" ");

export const IS_MAC = typeof navigator !== "undefined" && navigator.platform.includes("Mac");
export const BASIC_SETUP = { foldGutter: false, highlightActiveLine: true };
export const LINE_SELECTION = lineNumbers({
  domEventHandlers: {
    mousedown(view, block, event) {
      if ((event as MouseEvent).button !== 0) return false;
      const line = view.state.doc.lineAt(block.from);
      const end = line.to < view.state.doc.length ? line.to + 1 : line.to;
      view.focus();
      view.dispatch({ selection: { anchor: line.from, head: end }, userEvent: "select.pointer" });
      return true;
    },
  },
});
export const PANEL_THEME = Prec.highest(
  EditorView.theme({
    "&": {
      fontSize: "var(--text-caption)",
      backgroundColor: "transparent",
      color: "var(--misty-theme-text)",
    },
    "&.cm-focused": {
      outline: "none",
    },
    ".cm-content": {
      caretColor: "var(--misty-theme-text-bright)",
      fontFamily: "var(--font-mono)",
    },
    ".cm-cursor, .cm-dropCursor": {
      borderLeftColor: "var(--misty-theme-text-bright)",
    },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      {
        backgroundColor: "var(--color-control-active)",
      },
    ".cm-activeLine": {
      backgroundColor: "var(--color-row-hover)",
    },
    ".cm-gutters": {
      backgroundColor: "transparent",
      color: "var(--misty-theme-text-muted)",
      borderRight: "var(--hairline, 1px) solid var(--color-charcoal-border)",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "var(--color-row-hover)",
      color: "var(--misty-theme-text)",
    },
    ".cm-tooltip": {
      backgroundColor: "var(--misty-theme-card)",
      color: "var(--misty-theme-text)",
      border: "var(--hairline, 1px) solid var(--color-charcoal-border)",
    },
    ".cm-tooltip-autocomplete > ul > li[aria-selected]": {
      backgroundColor: "var(--color-row-active)",
      color: "var(--misty-theme-text-bright)",
    },
    // A key otherwise, which phones draw as an emoji.
    ".cm-completionIcon-keyword:after": { content: "'k'" },
    ".cm-panels": {
      backgroundColor: "var(--misty-theme-sidebar)",
      color: "var(--misty-theme-text)",
    },
  }),
);
