// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// Custom Tiptap nodes per docs/15 §4. Node and attribute names are part of the
// file format: never rename them. Their views are the host app's (`views.ts`).
import { InputRule, Mark, Node, mergeAttributes, type Editor } from "@tiptap/core";
import { Plugin, PluginKey, TextSelection } from "@tiptap/pm/state";
import Image from "@tiptap/extension-image";
import CodeBlock from "@tiptap/extension-code-block";
import { bridge } from "../lib/bridge";
import { createStore } from "../lib/store";
import { clampWidth } from "./imagelayout";
import { gridTemplate } from "./columns";
import { FILE_EVENT } from "./files/kind";
import { nodeViewOf } from "./views";

/** Callout colours and icons (the tone tokens, lucide names). */
export const TONES = ["blue", "green", "amber", "red", "purple", "pink", "gray"] as const;
export const CALLOUT_ICONS = ["lightbulb", "info", "target", "triangle-alert", "sparkles", "clock", "calendar", "flag", "star", "map-pin"];

// ---------- callout ----------

export const Callout = Node.create({
  name: "callout",
  group: "block",
  content: "paragraph+",
  defining: true,
  addAttributes() {
    return {
      tone: { default: "blue", parseHTML: (el) => el.getAttribute("data-tone") ?? "blue", renderHTML: (a) => ({ "data-tone": a.tone }) },
      icon: { default: "lightbulb", parseHTML: (el) => el.getAttribute("data-icon") ?? "lightbulb", renderHTML: (a) => ({ "data-icon": a.icon }) },
    };
  },
  parseHTML: () => [{ tag: 'div[data-type="callout"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "callout" }), 0],
  addNodeView: () => nodeViewOf("callout"),
});

// ---------- toggle ----------

export const Toggle = Node.create({
  name: "toggle",
  group: "block",
  content: "toggleSummary toggleContent",
  defining: true,
  addAttributes() {
    return { open: { default: true, parseHTML: (el) => el.getAttribute("data-open") !== "false", renderHTML: (a) => ({ "data-open": String(!!a.open) }) } };
  },
  parseHTML: () => [{ tag: 'div[data-type="toggle"]' }, { tag: "details" }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "toggle" }), 0],
  addNodeView: () => nodeViewOf("toggle"),
  addKeyboardShortcuts() {
    return {
      // ⌘/Ctrl+Enter anywhere inside a toggle opens or closes it: the chevron is not in the tab order.
      "Mod-Enter": ({ editor }) => {
        const { $from } = editor.state.selection;
        for (let d = $from.depth; d > 0; d--) {
          const n = $from.node(d);
          if (n.type.name !== "toggle") continue;
          const at = $from.before(d);
          const open = !n.attrs.open;
          return editor
            .chain()
            .command(({ tr }) => {
              tr.setNodeMarkup(at, undefined, { ...n.attrs, open });
              // Closing with the caret in the hidden body: move it to the summary.
              if (!open && $from.parent.type.name !== "toggleSummary") tr.setSelection(TextSelection.near(tr.doc.resolve(at + 2)));
              return true;
            })
            .run();
        }
        return false;
      },
      Enter: ({ editor }) => {
        const { $from, empty } = editor.state.selection;
        if (!empty || $from.parent.type.name !== "toggleSummary") return false;
        const toggle = $from.node($from.depth - 1);
        const togglePos = $from.before($from.depth - 1);
        return editor
          .chain()
          .command(({ tr }) => {
            tr.setNodeMarkup(togglePos, undefined, { ...toggle.attrs, open: true });
            // summary: togglePos+1 … ; content starts after summary
            const contentStart = togglePos + 1 + toggle.child(0).nodeSize;
            tr.setSelection(TextSelection.near(tr.doc.resolve(contentStart + 2)));
            return true;
          })
          .run();
      },
    };
  },
  addInputRules() {
    return [
      new InputRule({
        find: /^>>\s$/,
        handler: ({ state, range }) => {
          const $from = state.doc.resolve(range.from);
          if ($from.parent.type.name !== "paragraph") return null;
          const s = state.schema;
          const start = $from.before();
          const node = s.nodes.toggle.create({ open: true }, [s.nodes.toggleSummary.create(), s.nodes.toggleContent.create(null, s.nodes.paragraph.create())]);
          const tr = state.tr;
          tr.replaceWith(start, $from.after(), node);
          tr.setSelection(TextSelection.create(tr.doc, start + 2));
        },
      }),
    ];
  },
});

export const ToggleSummary = Node.create({
  name: "toggleSummary",
  content: "inline*",
  defining: true,
  parseHTML: () => [{ tag: 'div[data-type="toggleSummary"]' }, { tag: "summary" }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "toggleSummary", class: "toggle-summary" }), 0],
});

export const ToggleContent = Node.create({
  name: "toggleContent",
  content: "block+",
  defining: true,
  parseHTML: () => [{ tag: 'div[data-type="toggleContent"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "toggleContent", class: "toggle-content" }), 0],
});

// ---------- columns ----------

export const Columns = Node.create({
  name: "columns",
  group: "block",
  content: "column+",
  defining: true,
  isolating: true,
  addAttributes: () => ({
    // LAY-01 (ADR-025): whole percents per column, "25,75"; absent = equal widths.
    widths: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute("data-widths"),
      renderHTML: (a: Record<string, unknown>) => {
        const t = gridTemplate(a.widths as string | null);
        return t ? { "data-widths": String(a.widths), style: `grid-template-columns:${t}` } : {};
      },
    },
  }),
  parseHTML: () => [{ tag: 'div[data-type="columns"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "columns", class: "cols" }), 0],
});

export const Column = Node.create({
  name: "column",
  content: "block+",
  isolating: true,
  addAttributes: () => ({
    // Optional label line above the column's blocks (absent = none, "" = shown, empty).
    title: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute("data-title"),
      renderHTML: (a: Record<string, unknown>) => (a.title != null ? { "data-title": String(a.title) } : {}),
    },
  }),
  parseHTML: () => [{ tag: 'div[data-type="column"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "column", class: "column" }), 0],
});

// ---------- bookmark (link card) ----------

const atom = { group: "block", atom: true, selectable: true, draggable: true } as const;

export const Bookmark = Node.create({
  name: "bookmark",
  ...atom,
  addAttributes: () => ({ url: { default: "" }, title: { default: "" }, description: { default: "" }, site: { default: "" }, image: { default: "" } }),
  parseHTML: () => [{ tag: 'div[data-type="bookmark"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "bookmark" })],
  addNodeView: () => nodeViewOf("bookmark"),
});

// ---------- embed (sandboxed, allow-list) ----------

export const Embed = Node.create({
  name: "embed",
  ...atom,
  addAttributes: () => ({ provider: { default: "" }, url: { default: "" }, title: { default: "" } }),
  parseHTML: () => [{ tag: 'div[data-type="embed"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "embed" })],
  addNodeView: () => nodeViewOf("embed"),
});

// ---------- file attachment ----------

export { fmtSize } from "./files/kind";

/** Transient attr: the local upload id while bytes are in flight. Never part of exports. */
const uploadAttr = { upload: { default: null, rendered: false, keepOnSplit: false } };

export const FileAttachment = Node.create({
  name: "fileAttachment",
  ...atom,
  addAttributes: () => ({
    name: { default: "" },
    size: { default: 0 },
    url: { default: "" },
    mime: { default: "" },
    // FILE-01 (ADR-025): "card" | "preview"; absent = preview for PDFs, card otherwise.
    display: {
      default: null,
      parseHTML: (el: HTMLElement) => (["card", "preview"].includes(el.getAttribute("data-display") ?? "") ? el.getAttribute("data-display") : null),
      renderHTML: (a: Record<string, unknown>) => (a.display ? { "data-display": String(a.display) } : {}),
    },
    // Inline preview height in CSS px; absent = 70 % of the viewport, at most 900.
    height: {
      default: null,
      parseHTML: (el: HTMLElement) => Number(el.getAttribute("data-height")) || null,
      renderHTML: (a: Record<string, unknown>) => (a.height ? { "data-height": String(a.height) } : {}),
    },
    ...uploadAttr,
  }),
  parseHTML: () => [{ tag: 'div[data-type="fileAttachment"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "fileAttachment" })],
  addNodeView: () => nodeViewOf("fileAttachment"),
  addKeyboardShortcuts() {
    // Enter or Space on a selected attachment opens the preview: the view listens for FILE_EVENT
    // on the element marked `data-file-view` (it has no other handle from the editor).
    const preview = ({ editor }: { editor: Editor }) => {
      const sel = editor.state.selection as unknown as { node?: { type: { name: string } }; from: number };
      if (sel.node?.type.name !== "fileAttachment") return false;
      const dom = editor.view.nodeDOM(sel.from) as HTMLElement | null;
      const el = dom?.querySelector?.("[data-file-view]");
      if (!el) return false;
      el.dispatchEvent(new CustomEvent(FILE_EVENT, { detail: "preview" }));
      return true;
    };
    return { Enter: preview, Space: preview };
  },
});

// ---------- image with caption and upload ----------

export type ImageAlign = "left" | "center" | "right";

export const CanvasImage = Image.extend({
  draggable: true,
  addAttributes() {
    return {
      ...this.parent?.(),
      caption: { default: "", parseHTML: (el: HTMLElement) => el.getAttribute("data-caption") ?? "", renderHTML: (a: Record<string, unknown>) => ({ "data-caption": a.caption }) },
      // Optional layout (ADR-023): width in % of the text column, alignment. Default = full width, centred.
      width: {
        default: null,
        parseHTML: (el: HTMLElement) => clampWidth(el.getAttribute("data-width")),
        renderHTML: (a: Record<string, unknown>) => (a.width ? { "data-width": String(a.width) } : {}),
      },
      align: {
        default: null,
        parseHTML: (el: HTMLElement) => (["left", "right"].includes(el.getAttribute("data-align") ?? "") ? el.getAttribute("data-align") : null),
        renderHTML: (a: Record<string, unknown>) => (a.align ? { "data-align": String(a.align) } : {}),
      },
      ...uploadAttr,
    };
  },
  addNodeView() {
    return nodeViewOf("image");
  },
}).configure({ inline: false, allowBase64: true });

// ---------- code block: lazy highlighting ----------

type HighlightModule = typeof import("./highlight");
/** The highlighting module once loaded (its `detect` guesses a language), for code block views. */
export const hlStore = createStore<HighlightModule | null>(null);
let hlLoad: Promise<HighlightModule> | null = null;
export const loadHighlight = () => (hlLoad ??= import("./highlight").then((m) => (hlStore.set(m), m)));
const hlInstalled = new WeakSet<Editor>();

function hasCodeBlock(editor: Editor) {
  let found = false;
  editor.state.doc.descendants((n) => {
    if (found) return false;
    if (n.type.name === "codeBlock") found = true;
    return !found;
  });
  return found;
}

/** Load the grammars after first paint, and only once the document has a code block. */
function ensureHighlight(editor: Editor) {
  if (hlInstalled.has(editor) || !hasCodeBlock(editor)) return;
  hlInstalled.add(editor);
  requestAnimationFrame(() =>
    window.setTimeout(() => {
      loadHighlight()
        .then((m) => m.installHighlight(editor))
        .catch(() => hlInstalled.delete(editor));
    }, 0),
  );
}

export const CanvasCodeBlock = CodeBlock.extend({
  addNodeView() {
    return nodeViewOf("codeBlock");
  },
  onCreate() {
    ensureHighlight(this.editor);
  },
  onUpdate() {
    ensureHighlight(this.editor);
  },
});

// ---------- database, board, spreadsheet, chart (data models in packages/canvas, views the host's) ----------

export const Database = Node.create({
  name: "database",
  ...atom,
  addAttributes: () => ({ dbId: { default: "" } }),
  parseHTML: () => [{ tag: 'div[data-type="database"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "database" })],
  addNodeView: () => nodeViewOf("database"),
});

export const Board = Node.create({
  name: "board",
  ...atom,
  addAttributes: () => ({ boardId: { default: "" } }),
  parseHTML: () => [{ tag: 'div[data-type="board"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "board" })],
  addNodeView: () => nodeViewOf("board"),
});

export const CHART_ATTRS = ["kind", "title", "src", "sheetId", "sheet", "r0", "r1", "c0", "c1", "dbId", "groupBy", "agg", "field", "xLabel", "yLabel"] as const;
const CHART_DEFAULT: Record<string, string> = { kind: "bar", agg: "count" };

export const Chart = Node.create({
  name: "chart",
  ...atom,
  addAttributes: () => ({
    ...Object.fromEntries(CHART_ATTRS.map((k) => [k, { default: CHART_DEFAULT[k] ?? "" }])),
    legend: { default: true },
  }),
  parseHTML: () => [{ tag: 'div[data-type="chart"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "chart" })],
  addNodeView: () => nodeViewOf("chart"),
});

export const Spreadsheet = Node.create({
  name: "spreadsheet",
  ...atom,
  addAttributes: () => ({ sheetId: { default: "" } }),
  parseHTML: () => [{ tag: 'div[data-type="spreadsheet"]' }],
  renderHTML: ({ HTMLAttributes }) => ["div", mergeAttributes(HTMLAttributes, { "data-type": "spreadsheet" })],
  addNodeView: () => nodeViewOf("spreadsheet"),
});

// ---------- comment mark ----------

export const CommentMark = Mark.create({
  name: "commentMark",
  inclusive: false,
  excludes: "",
  addAttributes: () => ({
    threadId: { default: null, parseHTML: (el) => el.getAttribute("data-thread"), renderHTML: (a) => ({ "data-thread": a.threadId }) },
  }),
  parseHTML: () => [{ tag: "span[data-thread]" }],
  renderHTML: ({ HTMLAttributes }) => ["span", mergeAttributes(HTMLAttributes, { class: "cmt" }), 0],
  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey("commentClick"),
        props: {
          handleClick: (_view, _pos, event) => {
            const el = (event.target as HTMLElement | null)?.closest?.(".cmt[data-thread]");
            if (!el) return false;
            bridge.openThread(el.getAttribute("data-thread") ?? "");
            return false;
          },
        },
      }),
    ];
  },
});
