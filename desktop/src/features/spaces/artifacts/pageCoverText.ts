import type { JSONContent } from "@tiptap/core";
import { pageJSON, rowsText } from "@misty-ui/desktop/page/engine";
import * as Y from "yjs";
import { loadPage, pageMeta } from "@/features/spaces/page/pageCodec";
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

/** What a page's card shows: its title and how it starts. */
export function pageCover(name: string, text: string): { title: string; blocks: Block[] } {
  const doc = new Y.Doc();
  try {
    loadPage(doc, text);
    const title = String(pageMeta(doc).get("title") ?? "").trim() || artifactDisplayTitle(name);
    return { title, blocks: blocksOf(pageJSON(doc).content ?? []).slice(0, MOST_BLOCKS) };
  } finally {
    doc.destroy();
  }
}
