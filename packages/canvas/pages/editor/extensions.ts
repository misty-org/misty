// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// The block document's editor, without its chrome: the Tiptap extension set the canvas editor
// assembles, pasting and dropping (links, files), its keyboard, collaborators' carets, the
// late plugins (the "/" menu, @mentions, autolink) and the measurements behind presence bars.
// The host app makes the editor (`useEditor({ ...canvasEditorOptions(…) })`) and draws the rest.
import { Extension, type AnyExtension, type Editor } from "@tiptap/core";
import { Plugin, PluginKey, type Transaction } from "@tiptap/pm/state";
import Collaboration, { isChangeOrigin } from "@tiptap/extension-collaboration";
import CollaborationCaretBase from "@tiptap/extension-collaboration-caret";
import { yCursorPlugin } from "@tiptap/y-tiptap";
import { TaskItem } from "@tiptap/extension-list/task-item";
import { TaskList } from "@tiptap/extension-list/task-list";
import Highlight from "@tiptap/extension-highlight";
import { Placeholder } from "@tiptap/extensions/placeholder";
import type * as Y from "yjs";
import type { Awareness } from "y-protocols/awareness";
import { accessNote, nameWithDetail, secondLine, type CanvasUser, type Role } from "../../shared";
import { postToHost } from "../host/host";
import { bridge } from "../lib/bridge";
import { readableOn } from "../lib/color";
import { bookmarkNode, hostOf, resolveEmbed } from "../lib/embeds";
import { peopleRef } from "../lib/people";
import { createStore } from "../lib/store";
import { markPending } from "../lib/unfurl";
import { insertUploads } from "../lib/uploads";
import { BASE_EXTENSIONS } from "./base";
import { BlockId } from "./blockId";
import { duplicateBlock, moveBlock, openBlockMenuAtCaret, topBlockAt } from "./blockops";
import { loadBoard, loadDatabase } from "./blockdata";
import { CanvasLink } from "./canvaslink";
import { caretClampPlugin, caretFilter } from "./carets";
import { ColumnTools } from "./columns";
import { deferFirstRender, renderContent } from "./firstrender";
import { DateMention, TextColorMark } from "./inline";
import type { MentionItem } from "./late";
import { mentionNode } from "./link";
import { openLinkActions, openLinkEditor } from "./linkstate";
import { Board, Bookmark, Callout, Chart, Column, Columns, CommentMark, Database, Embed, FileAttachment, CanvasCodeBlock, CanvasImage, Spreadsheet, Toggle, ToggleContent, ToggleSummary } from "./nodes";
import { withInputRules } from "./profile";
import { TableNodes } from "./table";
import { trackTable } from "./tablestate";

export { renderContent };

/** A cursor label (docs/21): "Asha Rao · Design" when the name is shared, as the viewer sees it. */
export function caretCaption(u: { id?: string; name?: string; detail?: string }): string {
  const name = u.name ?? "";
  const people = peopleRef.current;
  return !people || !u.detail ? name : nameWithDetail({ id: u.id ?? "", name, detail: u.detail }, people.dupes());
}

export function initialsOf(name: string) {
  const p = name.trim().split(/\s+/);
  return ((p[0]?.[0] ?? "") + (p.length > 1 ? p[p.length - 1][0] : "")).toUpperCase();
}

/** A person's colour: theirs from the bridge's users, else one picked from their id. */
export function colorFor(id: string): string {
  const u = bridge.env?.users?.find((x) => x.id === id) ?? (bridge.env?.me?.id === id ? bridge.env.me : undefined);
  if (u) return u.color;
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return ["#2a5ad7", "#7a45f0", "#e5602a", "#0e9a78", "#d63f78", "#b7791f", "#0b7fa6"][h % 7];
}

// ---------- paste a URL → offer link / card / embed ----------

export interface PasteOffer {
  url: string;
  from: number;
  to: number;
  rect: DOMRect;
}
/** A URL just pasted as a link: the host offers to turn it into a card or an embed (`pasteAs`). */
export const pasteStore = createStore<PasteOffer | null>(null);

export const PasteUrl = Extension.create({
  name: "pasteUrl",
  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: new PluginKey("pasteUrl"),
        props: {
          handlePaste(view, event) {
            const text = event.clipboardData?.getData("text/plain")?.trim() ?? "";
            if (!/^https?:\/\/\S+$/.test(text) || !view.state.selection.empty) return false;
            const { from } = view.state.selection;
            if (view.state.selection.$from.parent.type.spec.code) return false;
            editor.chain().insertContent({ type: "text", text, marks: [{ type: "link", attrs: { href: text } }] }).run();
            const to = from + text.length;
            const c = view.coordsAtPos(to);
            pasteStore.set({ url: text, from, to, rect: new DOMRect(c.left, c.top, 1, c.bottom - c.top) });
            return true;
          },
        },
      }),
    ];
  },
});

/** Whether a pasted URL can be embedded (YouTube, Vimeo, Loom, Figma, Google Maps). */
export const canEmbed = (url: string) => !!resolveEmbed(url);

/** Keeps a pasted URL as a link, or replaces it with a link card or an embed. */
export function pasteAs(editor: Editor, o: PasteOffer, as: "link" | "card" | "embed"): void {
  pasteStore.set(null);
  if (as === "link") return;
  let node: object;
  if (as === "card") {
    markPending(o.url);
    node = bookmarkNode(o.url);
  } else {
    const embed = resolveEmbed(o.url);
    if (!embed) return;
    node = { type: "embed", attrs: { provider: embed.provider, url: o.url, title: hostOf(o.url) } };
  }
  const $p = editor.state.doc.resolve(o.from);
  const blockEnd = $p.after(1);
  const blockEmpty = editor.state.doc.textBetween($p.before(1), blockEnd).trim() === o.url;
  let c = editor.chain().focus().deleteRange({ from: o.from, to: o.to });
  if (blockEmpty) c = c.insertContent(node);
  else c = c.insertContentAt(blockEnd - (o.to - o.from), node);
  c.run();
}

// ---------- paste / drop files → upload (WEB-03) ----------

export const FileDrop = Extension.create({
  name: "fileDrop",
  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: new PluginKey("fileDrop"),
        props: {
          handlePaste(_view, event) {
            const files = Array.from(event.clipboardData?.files ?? []);
            if (!files.length || !editor.isEditable) return false;
            return insertUploads(editor, files);
          },
          handleDrop(view, event, _slice, moved) {
            const files = Array.from(event.dataTransfer?.files ?? []);
            if (moved || !files.length || !editor.isEditable) return false;
            event.preventDefault();
            let pos = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
            if (pos !== undefined) {
              // Drop between blocks, not inside a word.
              const $p = view.state.doc.resolve(pos);
              if ($p.depth > 0) pos = $p.after(1);
            }
            return insertUploads(editor, files, pos);
          },
        },
      }),
    ];
  },
});

// ---------- keyboard: ⌘K link, ⌘/ block menu, ⌘D duplicate, ⌘⇧↑/↓ move; clicks on links and mentions ----------

/** Mentions and links clicked tell the host (`UI_Mention_Click`, `UI_Link_Click`, see `host/host.ts`). */
export const EditorKeys = Extension.create({
  name: "canvasKeys",
  addKeyboardShortcuts() {
    const e = this.editor;
    const block = () => (e.isEditable ? topBlockAt(e.state, e.state.selection.from) : null);
    return {
      "Mod-k": () => openLinkEditor(e),
      "Mod-/": () => e.isEditable && openBlockMenuAtCaret(e),
      "Mod-d": () => {
        const b = block();
        return b ? duplicateBlock(e, b.pos, b.node) : false;
      },
      "Mod-Shift-ArrowUp": () => {
        const b = block();
        return b ? (moveBlock(e, b.pos, b.node, -1), true) : false;
      },
      "Mod-Shift-ArrowDown": () => {
        const b = block();
        return b ? (moveBlock(e, b.pos, b.node, 1), true) : false;
      },
    };
  },
  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: new PluginKey("canvasClicks"),
        props: {
          handleClick(view, pos, event) {
            const t = event.target as HTMLElement | null;
            const mention = t?.closest?.(".mention[data-id]");
            if (mention) {
              postToHost("UI_Mention_Click", { id: mention.getAttribute("data-id") });
              return false;
            }
            const a = t?.closest?.("a[href]");
            if (!a || !view.dom.contains(a)) return false;
            const href = a.getAttribute("href") ?? "";
            if (!editor.isEditable) {
              postToHost("UI_Link_Click", { url: href });
              return false;
            }
            if (event.metaKey || event.ctrlKey) {
              postToHost("UI_Link_Click", { url: href });
              bridge.linkClick(href);
              return true;
            }
            // Let the caret land first, then offer open / edit / copy / remove.
            window.setTimeout(() => openLinkActions(editor, pos), 0);
            return false;
          },
        },
      }),
    ];
  },
});

// ---------- carets ----------

/** Carets with the awareness filter (`caretFilter`) and labels kept inside the text column. */
export const CollaborationCaret = CollaborationCaretBase.extend({
  addProseMirrorPlugins() {
    const [listener] = this.parent?.() ?? [];
    const o = this.options;
    return [
      ...(listener ? [listener] : []),
      yCursorPlugin(o.provider.awareness, {
        awarenessStateFilter: caretFilter,
        cursorBuilder: (u) => o.render(u as Record<string, string>),
        selectionBuilder: (u) => o.selectionRender(u as Record<string, string>),
      }),
      caretClampPlugin(),
    ];
  },
});

/** The default caret: a bar in the person's colour with their name on a tag. */
export function caretElement(u: Record<string, string>): HTMLElement {
  const c = document.createElement("span");
  c.className = "collaboration-carets__caret";
  c.style.borderColor = u.color;
  if (u.id) c.dataset.uid = u.id;
  const l = document.createElement("div");
  l.className = "collaboration-carets__label";
  l.style.background = u.color;
  l.style.color = readableOn(u.color);
  l.textContent = caretCaption(u as { id?: string; name?: string; detail?: string });
  c.append(l);
  return c;
}

/** The default selection: a wash of the person's colour. */
export function caretSelection(u: Record<string, string>) {
  return {
    nodeName: "span",
    class: "collaboration-carets__selection",
    style: `background-color: color-mix(in srgb, ${u.color} 20%, transparent)`,
    "data-user": u.name,
  };
}

// ---------- the extension set ----------

export interface CanvasEditorConfig {
  doc: Y.Doc;
  awareness: Awareness;
  role: Role;
  me: CanvasUser;
  /** An editor inside another: no pasting or dropping of files, no link offers, no editor keys. */
  nested?: boolean;
  /** The caret's DOM (default `caretElement`) and the selection's attributes (default `caretSelection`). */
  caret?: (u: Record<string, string>) => HTMLElement;
  selection?: (u: Record<string, string>) => Record<string, string>;
  /** Placeholder text per empty node (default: "Heading", "Toggle", "Type '/' for blocks"). */
  placeholder?: (node: { type: { name: string } }) => string;
  /** More extensions, after the canvas's own. */
  extra?: AnyExtension[];
}

const MentionNode = mentionNode(colorFor);

/** Every extension the canvas editor uses, in its order. */
export function canvasExtensions(c: CanvasEditorConfig): AnyExtension[] {
  return [
    ...BASE_EXTENSIONS,
    CanvasCodeBlock,
    BlockId,
    Collaboration.configure({ document: c.doc, field: "content", ySyncOptions: deferFirstRender() }),
    CollaborationCaret.configure({
      provider: { awareness: c.awareness },
      user: { id: c.me.id, name: c.me.name, color: c.me.color, role: c.role },
      render: c.caret ?? caretElement,
      selectionRender: c.selection ?? caretSelection,
    }),
    TaskList,
    TaskItem.configure({ nested: true }),
    ...TableNodes,
    Highlight,
    Placeholder.configure({
      includeChildren: true,
      showOnlyCurrent: true,
      placeholder: ({ node }) =>
        c.placeholder ? c.placeholder(node) : node.type.name === "heading" ? "Heading" : node.type.name === "toggleSummary" ? "Toggle" : "Type '/' for blocks",
    }),
    MentionNode,
    DateMention,
    CanvasLink,
    TextColorMark,
    Callout,
    Toggle,
    ToggleSummary,
    ToggleContent,
    Columns,
    Column,
    ColumnTools,
    Bookmark,
    Embed,
    FileAttachment,
    CanvasImage,
    Database,
    Board,
    Spreadsheet,
    Chart,
    CommentMark,
    ...(c.nested ? [] : [FileDrop, PasteUrl, EditorKeys]),
    ...(c.extra ?? []),
  ] as AnyExtension[];
}

/** The `useEditor` options: the extensions, the input rules the editor profile allows, and the
 *  canvas's own settings. Node views must be registered (`setNodeViews`) before this runs. */
export function canvasEditorOptions(c: CanvasEditorConfig) {
  return {
    editable: c.role === "edit",
    immediatelyRender: true,
    shouldRerenderOnTransaction: false,
    ...withInputRules(canvasExtensions(c)),
  };
}

// ---------- after the editor exists ----------

/** Who `@` offers: the host's search mapped to mention items (at most eight). */
export function mentionSearch(searchUsers: (q: string) => Promise<CanvasUser[]>) {
  return async (q: string): Promise<MentionItem[]> => {
    const people = peopleRef.current;
    return (await searchUsers(q)).slice(0, 8).map((u) => ({
      id: u.id,
      label: u.name,
      color: u.color,
      avatar: u.avatar,
      initials: people?.initialsOf(u.id, u.name),
      second: secondLine(u),
      note: accessNote(u) ?? undefined,
      dup: !!people?.isDuplicate(u.name),
    }));
  };
}

/** Right after first paint: the "/" menu, @mentions, autolink and link-on-paste, and the drop and
 *  gap cursors. Returns a cancel for an editor that goes away first. */
export function startLatePlugins(editor: Editor, searchUsers: (q: string) => Promise<CanvasUser[]>, nested = false): () => void {
  let off = false;
  const t = window.setTimeout(() => {
    void import("./late")
      .then((m) => {
        if (!off) m.installLate(editor, mentionSearch(searchUsers), nested);
      })
      .catch(() => undefined);
  }, 0);
  return () => {
    off = true;
    window.clearTimeout(t);
  };
}

/** Warms the database and board models once the page is idle, so inserting one is instant. */
export function warmBlockData(after = 2500): () => void {
  const t = window.setTimeout(() => {
    void loadDatabase().catch(() => undefined);
    void loadBoard().catch(() => undefined);
  }, after);
  return () => window.clearTimeout(t);
}

/** Sets `typing` in the awareness while the person types (cleared 1.5 s after the last change). */
export function trackTyping(editor: Editor, awareness: Awareness): () => void {
  let t: number | undefined;
  const on = ({ transaction }: { transaction: Transaction }) => {
    if (!transaction.docChanged || isChangeOrigin(transaction)) return;
    if (!awareness.getLocalState()?.typing) awareness.setLocalStateField("typing", true);
    window.clearTimeout(t);
    t = window.setTimeout(() => awareness.setLocalStateField("typing", false), 1500);
  };
  editor.on("transaction", on);
  return () => {
    editor.off("transaction", on);
    window.clearTimeout(t);
  };
}

export { trackTable };

/** The editor's DOM, or null before the view is mounted (tiptap throws then). */
export function viewDom(editor: Editor): HTMLElement | null {
  try {
    return editor.view.dom as HTMLElement;
  } catch {
    return null;
  }
}

export interface PeerBar {
  key: string;
  top: number;
  height: number;
  color: string;
}

/** Where collaborators' carets are, as one bar per top-level block, relative to the editor's
 *  offset parent (block-level presence, docs/06 §3). Empty when nobody else has a caret. */
export function measurePeerBars(editor: Editor): PeerBar[] {
  const dom = viewDom(editor);
  if (!dom) return [];
  const carets = dom.querySelectorAll<HTMLElement>(".collaboration-carets__caret");
  if (!carets.length) return [];
  const host = dom.offsetParent as HTMLElement | null;
  if (!host) return [];
  const hr = host.getBoundingClientRect();
  const out: PeerBar[] = [];
  const seen = new Set<Element>();
  carets.forEach((c) => {
    let blk: HTMLElement | null = c;
    while (blk && blk.parentElement !== dom) blk = blk.parentElement;
    if (!blk || seen.has(blk)) return;
    seen.add(blk);
    const r = blk.getBoundingClientRect();
    out.push({ key: (c.dataset.uid ?? "") + out.length, top: r.top - hr.top + 4, height: Math.max(12, r.height - 8), color: c.style.borderColor });
  });
  return out;
}

/** Calls `fn` with fresh peer bars (once a frame) as carets, the document or the layout change. */
export function watchPeerBars(editor: Editor, awareness: Awareness, fn: (bars: PeerBar[]) => void): () => void {
  let raf = 0;
  const calc = () => {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(() => fn(measurePeerBars(editor)));
  };
  awareness.on("change", calc);
  editor.on("transaction", calc);
  const ro = new ResizeObserver(calc);
  let tries = 0;
  const watch = () => {
    const dom = viewDom(editor);
    if (dom) ro.observe(dom);
    else if (tries++ < 60) raf = requestAnimationFrame(watch);
  };
  watch();
  calc();
  return () => {
    cancelAnimationFrame(raf);
    awareness.off("change", calc);
    editor.off("transaction", calc);
    ro.disconnect();
  };
}
