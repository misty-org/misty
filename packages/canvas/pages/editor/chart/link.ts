// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// SHEET-06 (frame 8a): keeps a spreadsheet opened as a live view of a database in step with it
// (sheet/link.ts has the layout). A record or field change made here is written into the cells
// (rows and columns added or removed by the person who made it; on open, by the first person
// present); an edit in a field column is written back to the record. Formulas go in the free
// columns on the right. The host's spreadsheet view starts it while a linked sheet is shown.
import type * as Y from "yjs";
import type { BlockEnv } from "../../../shared";
import { loadDatabase, loadSheet } from "../blockdata";
import { isLeader } from "../viewlogic";
import { linkedSnapshot } from "./place";

export interface SheetLinkOptions {
  /** The document holding the spreadsheet block. */
  doc: Y.Doc;
  /** The spreadsheet block's id. */
  block: string;
  /** The document holding the database (usually the same). */
  dbDoc: Y.Doc;
  dbId: string;
  env: BlockEnv;
  /** True for one person present, who repairs structure on open (default: the lowest client id). */
  leader?: () => boolean;
  /** The database's name, whenever it is read. */
  onName?: (name: string) => void;
}

/** The database a spreadsheet block is a live view of, or "" (its `link`). */
export function linkedDbOf(doc: Y.Doc, sheetId: string): string {
  const m = doc.getMap("sheets").get(sheetId) as Y.Map<unknown> | undefined;
  const link = m?.get("link") as Y.Map<unknown> | undefined;
  return String(link?.get("db") ?? "");
}

/** Starts keeping the sheet and the database in step; returns the stop. */
export function linkSheetToDb(o: SheetLinkOptions): () => void {
  const { doc, block, dbDoc, dbId, env } = o;
  const leader = o.leader ?? (() => isLeader());
  const canEdit = env.role === "edit";
  let off = false;
  const cleanup: (() => void)[] = [];
  void Promise.all([loadSheet(), loadDatabase()]).then(([s, d]) => {
    if (off) return;
    const users = [env.me, ...env.users];
    const push = async (structure: boolean) => {
      const snap = await linkedSnapshot(dbDoc, dbId, users);
      if (off || !snap) return;
      o.onName?.(snap.name || "Database");
      if (canEdit) s.syncLinked(doc, block, snap, structure);
    };
    void push(leader());
    const dbRoot = dbDoc.getMap("databases");
    const onDb = (_: unknown, tr: Y.Transaction) => {
      if (tr.origin !== s.LINK_ORIGIN) void push(tr.local);
    };
    dbRoot.observeDeep(onDb);
    cleanup.push(() => dbRoot.unobserveDeep(onDb));
    const bm = s.blockMap(doc, block);
    if (!bm || !canEdit) return;
    let warned = false;
    const onSheet = async (_: unknown, tr: Y.Transaction) => {
      if (!tr.local || tr.origin === s.LINK_ORIGIN) return;
      const snap = await linkedSnapshot(dbDoc, dbId, users);
      if (off || !snap) return;
      const out = s.linkedEdits(doc, block, snap);
      for (const w of out.writes) {
        const f = snap.fields.find((x) => x.id === w.field)!;
        d.setCell(dbDoc, dbId, w.row, w.field, d.coerce(w.text, f.type as never, users));
      }
      if (out.refused && !warned) {
        warned = true;
        env.toast("Formulas go in the columns to the right of the database’s fields.");
      }
    };
    bm.observeDeep(onSheet);
    cleanup.push(() => bm.unobserveDeep(onSheet));
  });
  return () => {
    off = true;
    cleanup.forEach((f) => f());
  };
}
