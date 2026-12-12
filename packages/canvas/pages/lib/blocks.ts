// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// The one way to reach a database's, board's or spreadsheet's data: every block lives under its
// root (`databases`, `boards`, `sheets`) of the document it was made in. Code that reads or writes
// blocks goes through here rather than `doc.getMap("databases")`.
import * as Y from "yjs";

export type BlockRoot = "databases" | "boards" | "sheets";

/** The document that holds the block. */
export function blockDoc(doc: Y.Doc, _id: string): Y.Doc {
  return doc;
}

/** The block's map; `undefined` when it is not there. */
export function blockMap(doc: Y.Doc, root: BlockRoot, id: string): Y.Map<unknown> | undefined {
  const v = doc.getMap(root).get(id);
  return v instanceof Y.Map ? v : undefined;
}

/** Every block of `root`. */
export function eachBlock(doc: Y.Doc, root: BlockRoot, fn: (m: Y.Map<unknown>, id: string) => void) {
  doc.getMap(root).forEach((v, id) => {
    if (v instanceof Y.Map) fn(v, id);
  });
}

/** Calls `fn` on any change to a block of `root`. Returns the unsubscribe. */
export function observeBlocks(doc: Y.Doc, root: BlockRoot, fn: () => void): () => void {
  const m = doc.getMap(root);
  m.observeDeep(fn);
  return () => m.unobserveDeep(fn);
}
