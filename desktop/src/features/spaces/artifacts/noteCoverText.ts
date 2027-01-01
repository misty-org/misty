import type { JSONContent } from "@tiptap/core";
import { noteJSON, rowsText } from "@features/spaces/note/noteEngine";
import * as Y from "yjs";
import { loadNote, noteMeta } from "@features/spaces/note/noteCodec";
import type { Block } from "./artifactCovers";
import { artifactDisplayTitle } from "./artifactKinds";

const MOST_BLOCKS = 40;
const names = { file: () => "" };

function blocksOf(rows: JSONContent[]): Block[] {
  return rows.flatMap((row) => {
    const [lead, ...below] = row.content ?? [];
    if (lead?.type === "columns")
      return (lead.content ?? []).flatMap((column) => blocksOf(column.content ?? []));
    const text = rowsText([{ ...row, content: lead ? [lead] : [] }], names)
      .replace(/\s+/g, " ")
      .trim();
    const heading = lead?.type === "line" && lead.attrs?.kind === "heading";
    return [...(text ? [{ heading, text }] : []), ...blocksOf(below)];
  });
}

/** What a note's card shows: its title and how it starts. */
export function noteCover(name: string, text: string): { title: string; blocks: Block[] } {
  const doc = new Y.Doc();
  try {
    loadNote(doc, text);
    const title = String(noteMeta(doc).get("title") ?? "").trim() || artifactDisplayTitle(name);
    return { title, blocks: blocksOf(noteJSON(doc).content ?? []).slice(0, MOST_BLOCKS) };
  } finally {
    doc.destroy();
  }
}
