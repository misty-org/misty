// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// What the block menu does (turn into, colour, columns, duplicate, link, comment, move, delete)
// and starting a comment from a selection. The menu itself is the host app's; duplicate, move,
// delete and turn into are in `blockops.ts` and `slash.ts`.
import type { Editor } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import type { Role } from "../../shared";
import { bridge } from "../lib/bridge";
import { createThread, newThreadId } from "../lib/comments";
import { toast } from "../lib/store";
import { deleteBlock } from "./blockops";
import { newBlockId } from "./blockId";
import { copyLinkTo } from "./blockLink";
import { featureOn, insertable } from "./profile";
import { TURN, kindOfNode, turnInto } from "./slash";

/** Blocks whose kind can be changed ("Turn into"). */
export const TEXTY = new Set(["paragraph", "heading", "bulletList", "orderedList", "taskList", "blockquote", "callout"]);

/** Starts a comment thread on the selection (or `range`): the thread in the `comments` root, the
 *  mark on the text for editors, then `onComment` opens it. */
export function startComment(editor: Editor, role: Role, onComment: (id: string) => void, range?: { from: number; to: number }) {
  const { from, to } = range ?? editor.state.selection;
  const quote = editor.state.doc.textBetween(from, to, " ").trim();
  // EDP-01: `[host.editor.features] comments = false`: no new threads (existing ones stay).
  if (!featureOn("comments")) return toast("Comments are off here", { icon: "message-square-plus" });
  if (!quote) return toast("Select some text to comment on", { icon: "message-square-plus" });
  const id = newThreadId();
  createThread(bridge.doc, id, quote);
  if (role === "edit") editor.chain().setTextSelection({ from, to }).setMark("commentMark", { threadId: id }).run();
  // The comment box takes focus: the selection toolbar must not linger over the text.
  editor.commands.blur();
  onComment(id);
}

/** Comments on a whole block: its text for a text block, else a thread quoting what it is. */
export function commentOnBlock(editor: Editor, pos: number, node: PMNode, onComment: (id: string) => void) {
  if (node.isTextblock || TEXTY.has(node.type.name)) return startComment(editor, "edit", onComment, { from: pos + 1, to: pos + node.nodeSize - 1 });
  const id = newThreadId();
  createThread(bridge.doc, id, node.type.name === "database" ? "Database" : node.type.name === "board" ? "Whiteboard" : node.textContent || "Block");
  onComment(id);
}

/** Gives the block a `blockId` (if it has none) and returns it; null for a node that takes none. */
export function ensureBlockId(editor: Editor, pos: number, node: PMNode): string | null {
  if (!("blockId" in node.attrs)) return null;
  const existing = node.attrs.blockId as string | null;
  if (existing) return existing;
  const id = newBlockId();
  editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { ...node.attrs, blockId: id }));
  return id;
}

/** "Copy link to block". */
export function copyBlockLinkAt(editor: Editor, pos: number, node: PMNode) {
  const id = ensureBlockId(editor, pos, node);
  if (!id) return toast("This block can't be linked", { icon: "link" });
  copyLinkTo(id);
}

/** The "Turn into" choices for a block: `[id, icon, label, current]`, by the editor profile. */
export function turnChoices(node: PMNode): [id: string, icon: string, label: string, current: boolean][] {
  if (!TEXTY.has(node.type.name)) return [];
  const kind = kindOfNode(node);
  return TURN.filter(([id]) => id === kind || insertable({ id })).map(([id, icon, label]) => [id, icon, label, id === kind]);
}

/** Turns the block at `pos` into `kind` (the caret moves into it first). */
export function turnBlockInto(editor: Editor, pos: number, kind: string) {
  editor.chain().focus().setTextSelection(Math.min(pos + 1, editor.state.doc.content.size)).run();
  turnInto(editor, kind);
}

/** Sets a callout's tone. */
export function setCalloutTone(editor: Editor, pos: number, node: PMNode, tone: string) {
  editor.chain().focus().command(({ tr }) => (tr.setNodeMarkup(pos, undefined, { ...node.attrs, tone }), true)).run();
}

/** Grows or shrinks a columns block to `n` columns. Removing one folds its content into the one
 *  before it, so nothing is lost; widths go back to equal. */
export function setColumnCount(editor: Editor, pos: number, n: number) {
  const s = editor.schema;
  editor
    .chain()
    .focus()
    .command(({ tr }) => {
      const cur = tr.doc.nodeAt(pos);
      if (!cur || cur.type.name !== "columns") return false;
      if (n > cur.childCount) {
        tr.insert(pos + cur.nodeSize - 1, s.nodes.column.create(null, s.nodes.paragraph.create()));
      } else if (n < cur.childCount && cur.childCount > 1) {
        const last = cur.child(cur.childCount - 1);
        const lastStart = pos + cur.nodeSize - 1 - last.nodeSize;
        const prevEnd = lastStart - 1;
        const keep = last.content.childCount === 1 && last.content.firstChild?.content.size === 0 ? null : last.content;
        tr.delete(lastStart, lastStart + last.nodeSize);
        if (keep) tr.insert(prevEnd, keep);
        tr.setNodeMarkup(pos, undefined, { ...cur.attrs, widths: null });
      }
      return true;
    })
    .run();
}

/** Deletes the block, with Undo in the notice. */
export function deleteBlockWithUndo(editor: Editor, pos: number, node: PMNode) {
  deleteBlock(editor, pos, node);
  toast("Block deleted", { icon: "trash-2", action: { label: "Undo", run: () => editor.commands.undo() } });
}
