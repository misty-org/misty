// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// FC-10: importing a file into the canvas, in the browser: Markdown (through `marked`) and HTML
// become blocks, a CSV a database. Spreadsheets (xlsx, ods) and diagrams (drawio, excalidraw)
// need a converter this engine doesn't carry. The host's dialog picks the file and the place.
import type { Editor } from "@tiptap/core";
import type * as Y from "yjs";
import type { FieldType } from "../../database";
import type { ImportFormat } from "../lib/importflag";
import { loadDatabase } from "./blockdata";
import { ensureBlockIdAt } from "./blockId";
import { topBlockAt } from "./blockops";

/** The formats `importInto` converts here. */
export const LOCAL_IMPORT_FORMATS: ImportFormat[] = ["md", "html", "csv"];

/** What a file is, by its name and type; null for anything else. */
export const formatOf = (f: File): ImportFormat | null =>
  /\.xlsx$/i.test(f.name) ? "xlsx" : /\.ods$/i.test(f.name) ? "ods" :
  /\.(drawio|xml)$/i.test(f.name) ? "drawio" : /\.excalidraw$/i.test(f.name) ? "excalidraw" :
  /\.csv$/i.test(f.name) || f.type === "text/csv" ? "csv" : /\.html?$/i.test(f.name) || f.type === "text/html" ? "html" : /\.(md|markdown)$/i.test(f.name) || f.type === "text/markdown" ? "md" : null;

/** Where an import goes: after the block with the caret (when there is one with text), or at the end. */
export function importTarget(editor: Editor, where: "after" | "end"): { pos: number; blockId: string | null; label?: string } {
  const b = editor.state.doc.childCount > 1 || editor.state.doc.textContent ? topBlockAt(editor.state, editor.state.selection.from) : null;
  const label = b?.node.textContent.trim().slice(0, 40);
  if (where === "after" && b && label) return { pos: b.pos + b.node.nodeSize, blockId: ensureBlockIdAt(editor, b.pos + 1), label };
  return { pos: editor.state.doc.content.size, blockId: null };
}

export type ImportResult = { kind: "blocks"; count: number } | { kind: "database"; dbId: string; rows: number };

/** Markdown or HTML as HTML for the editor to parse. */
export async function toHtml(format: "md" | "html", text: string): Promise<string> {
  return format === "md" ? ((await import("marked")).marked.parse(text, { async: false }) as string) : text;
}

/** Imports `text` at `pos`. A CSV becomes a database (with `types` for its columns when given). */
export async function importInto(editor: Editor, doc: Y.Doc, o: { format: ImportFormat; name: string; text: string; pos: number; types?: FieldType[] }): Promise<ImportResult> {
  if (o.format === "csv") {
    const { importCsvToDatabase } = await loadDatabase();
    const dbId = importCsvToDatabase(doc, o.text, o.name, { types: o.types });
    editor.chain().insertContentAt(o.pos, [{ type: "database", attrs: { dbId } }]).run();
    return { kind: "database", dbId, rows: Math.max(0, o.text.split(/\r?\n/).filter((l) => l.trim()).length - 1) };
  }
  if (o.format !== "md" && o.format !== "html") throw new Error(`Importing ${o.format} files isn't available here.`);
  const html = await toHtml(o.format, o.text);
  const before = editor.state.doc.childCount;
  editor.chain().insertContentAt(o.pos, html).run();
  return { kind: "blocks", count: Math.max(1, editor.state.doc.childCount - before) };
}

/** Replaces the whole canvas with an imported file (a new document made from it). */
export async function replaceWithImport(editor: Editor, doc: Y.Doc, o: { format: ImportFormat; name: string; text: string }): Promise<void> {
  if (o.format === "csv") {
    const { importCsvToDatabase } = await loadDatabase();
    const id = importCsvToDatabase(doc, o.text, o.name);
    editor.commands.setContent({ type: "doc", content: [{ type: "database", attrs: { dbId: id } }, { type: "paragraph" }] });
    return;
  }
  if (o.format !== "md" && o.format !== "html") throw new Error(`Importing ${o.format} files isn't available here.`);
  editor.commands.setContent(await toHtml(o.format, o.text));
}

/** Removes the top-level blocks with these `blockId`s in one transaction (an undoable local edit). */
export function removeBlocks(editor: Editor, ids: string[]): number {
  const want = new Set(ids);
  const ranges: [number, number][] = [];
  editor.state.doc.forEach((node, offset) => {
    if (want.has(node.attrs.blockId as string)) ranges.push([offset, offset + node.nodeSize]);
  });
  if (!ranges.length) return 0;
  const tr = editor.state.tr;
  for (const [from, to] of ranges.reverse()) tr.delete(from, to);
  editor.view.dispatch(tr);
  return ranges.length;
}
