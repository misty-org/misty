// Port of Orca 298e0587, editor/markdown-source-tools/monaco/
// monaco-markdown-doc-completions and monaco-markdown-doc-link-decorations.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { syntaxTree } from "@codemirror/language";
import { EditorState, type Text } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { notify } from "@misty/ui";
import { getMarkdownDocCompletionContext } from "./markdown_doc_completions";
import { getMarkdownDocLinkTarget } from "./markdown_doc_links";
import { createMarkdownFenceTracker } from "./markdown_fence_scanner";
import type { WorkspaceDocuments } from "./workspace_documents";

function fenceCursor() {
  return { through: 0, tracker: createMarkdownFenceTracker(), fenced: new Set<number>() };
}
// A Markdown language parser can still be loading when this file is opened.
// Track fences up to the viewport once per immutable document, independently.
const fences = new WeakMap<Text, ReturnType<typeof fenceCursor>>();
function insideFence(doc: Text, line: number) {
  let cursor = fences.get(doc);
  if (!cursor) {
    cursor = fenceCursor();
    fences.set(doc, cursor);
  }
  while (cursor.through < line) {
    const number = ++cursor.through;
    if (cursor.tracker.consume(doc.line(number).text) || cursor.tracker.insideFence)
      cursor.fenced.add(number);
  }
  return cursor.fenced.has(line);
}

// Advance through inline delimiters once per line, even for an untrusted
// document containing thousands of adjacent references.
function linkGuard(state: EditorState, number: number) {
  const line = state.doc.line(number);
  const delimiters = line.text.matchAll(/`+/g);
  let next = delimiters.next();
  let ticks = 0;
  return (start: number) => {
    if (insideFence(state.doc, number)) return true;
    const column = start - line.from;
    if (column > 0 && /[\\!]/.test(line.text[column - 1])) return true;
    while (!next.done && next.value.index < column) {
      const match = next.value;
      next = delimiters.next();
      if (match.index && line.text[match.index - 1] === "\\") continue;
      if (!ticks) ticks = match[0].length;
      else if (ticks === match[0].length) ticks = 0;
    }
    if (ticks) return true;
    for (let node = syntaxTree(state).resolveInner(start + 1, 1); ;) {
      // Lezer represents the inner [title] of [[title]] as a Link without
      // a URL. Suppress actual Markdown links, not those shortcut labels.
      if (node.name === "Link" && node.getChild("URL")) return true;
      if (/^(?:FencedCode|CodeBlock|InlineCode|Image|HTMLBlock)$/.test(node.name)) return true;
      if (!node.parent) return false;
      node = node.parent;
    }
  };
}

function linksOnLine(state: EditorState, number: number) {
  const line = state.doc.line(number);
  const links: { target: string; from: number; to: number }[] = [];
  let start = line.text.indexOf("[[");
  if (start === -1) return links;
  const blocked = linkGuard(state, number);
  while (start !== -1) {
    const end = line.text.indexOf("]]", start + 2);
    if (end === -1) break;
    const target = getMarkdownDocLinkTarget(line.text.slice(start + 2, end));
    const from = line.from + start;
    if (target && !blocked(from)) links.push({ from, to: line.from + end + 2, target });
    start = line.text.indexOf("[[", end + 2);
  }
  return links;
}

function linkAt(state: EditorState, pos: number) {
  return linksOnLine(state, state.doc.lineAt(pos).number).find(
    ({ from, to }) => pos >= from && pos <= to,
  );
}

function decorations(view: EditorView) {
  const marks = [];
  let through = 0;
  for (const { from, to } of view.visibleRanges) {
    const first = Math.max(through + 1, view.state.doc.lineAt(from).number);
    through = view.state.doc.lineAt(to).number;
    for (let n = first; n <= through; n++) {
      for (const link of linksOnLine(view.state, n)) {
        marks.push(
          Decoration.mark({
            class: "misty-document-link",
            attributes: { title: "Command-click or Ctrl-click to open this document" },
          }).range(link.from, link.to),
        );
      }
    }
  }
  return Decoration.set(marks);
}

const markLinks = ViewPlugin.fromClass(
  class {
    decorations;
    constructor(view: EditorView) {
      this.decorations = decorations(view);
    }
    update(update: ViewUpdate) {
      if (
        update.docChanged ||
        update.viewportChanged ||
        syntaxTree(update.startState) !== syntaxTree(update.state)
      )
        this.decorations = decorations(update.view);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

interface CompletionContext {
  state: EditorState;
  pos: number;
  aborted: boolean;
}
export async function suggestDocumentLinks(
  { suggest }: Pick<WorkspaceDocuments, "suggest">,
  context: CompletionContext,
) {
  const { state, pos } = context;
  if (state.readOnly || state.selection.ranges.length !== 1 || !state.selection.main.empty)
    return null;
  const row = state.doc.lineAt(pos);
  const cursor = pos - row.from;
  const match = getMarkdownDocCompletionContext(row.text.slice(0, cursor));
  if (!match) return null;
  const from = pos - match.partial.length;
  if (linkGuard(state, row.number)(from - 2)) return null;
  // CodeMirror may already have paired one or both closing brackets.
  const closing = row.text.startsWith("]]", cursor) ? 2 : row.text[cursor] === "]" ? 1 : 0;
  const matches = await suggest(match.partial);
  if (context.aborted || !matches.length) return null;
  return {
    from,
    filter: false,
    options: matches.map(({ label, detail, target }) => ({
      label,
      detail,
      type: "text",
      apply: target + "]".repeat(2 - closing),
    })),
  };
}

export function markdownSourceLinks(documents: WorkspaceDocuments) {
  const completion = (context: CompletionContext) => suggestDocumentLinks(documents, context);
  const open = (view: EditorView, pos: number) => {
    if (!view.dom.isConnected) return false;
    const link = linkAt(view.state, pos);
    if (!link) return false;
    void documents.open(link.target);
    return true;
  };
  return {
    extension: [
      markLinks,
      EditorView.editorAttributes.of({ "data-markdown-documents": "true" }),
      EditorState.languageData.of(() => [{ autocomplete: completion }]),
      EditorView.domEventHandlers({
        mousedown(event, view) {
          if (
            event.button !== 0 ||
            event.altKey ||
            event.shiftKey ||
            event.ctrlKey === event.metaKey ||
            event.defaultPrevented
          )
            return false;
          const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
          if (pos === null || !open(view, pos)) return false;
          event.preventDefault();
          return true;
        },
      }),
    ],
    follow(view: EditorView) {
      if (!open(view, view.state.selection.main.head))
        notify({ message: "Place the cursor in a [[document link]] to open it." });
    },
    insert(view: EditorView) {
      const { state } = view;
      if (state.readOnly || !view.dom.isConnected) return;
      const { from, to } = state.selection.main;
      const selection = state.sliceDoc(from, to);
      if (
        state.selection.ranges.length !== 1 ||
        /[[\]\r\n]/.test(selection) ||
        insideFence(state.doc, state.doc.lineAt(from).number)
      ) {
        notify({ message: "Choose one line of Markdown text outside a code block." });
        return;
      }
      view.focus();
      view.dispatch({
        changes: { from, to, insert: "[[" + selection + "]]" },
        selection: { anchor: from + 2 + selection.length },
        userEvent: "input.type",
      });
    },
  };
}
