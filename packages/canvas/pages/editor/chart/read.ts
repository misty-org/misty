// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// SHEET-06 (4h): what a chart block reads, from a spreadsheet range or a database, for the
// host's chart view. The sheet and database models (and the sheet's engine, for formula values)
// load once on first use.
import type * as Y from "yjs";
import type { BlockEnv } from "../../../shared";
import type * as SheetMod from "../../../sheet";
import type * as DbMod from "../../../database";
import { loadDatabase, loadSheet } from "../blockdata";
import { AGGS, fromGrid, fromGroups, parseNum, rangeA1, type Agg, type ChartAttrs, type ChartData } from "./data";

export interface ChartMods {
  sheet: typeof SheetMod;
  db: typeof DbMod;
  engine: SheetMod.SheetEngine | null;
}

let mods: Promise<ChartMods> | null = null;

/** The sheet and database models, and the sheet engine (null when it can't load). */
export function loadChartMods(): Promise<ChartMods> {
  return (mods ??= Promise.all([loadSheet(), loadDatabase()])
    .then(async ([sheet, db]) => ({ sheet, db, engine: await sheet.loadSheetEngine().catch(() => null) }))
    .catch((e) => ((mods = null), Promise.reject(e))));
}

export interface ChartRead {
  data: ChartData | null;
  /** Why there is nothing to draw. */
  why?: string;
  /** For the chart's panel: the range as A1 and the database's fields. */
  a1?: string;
  fields?: DbMod.DbField[];
  dbName?: string;
}

/** A chart of a spreadsheet range: the cells' shown values (formulas computed). */
export function readSheetChart(m: ChartMods, doc: Y.Doc, a: ChartAttrs): ChartRead {
  const sheets = m.sheet.readSheets(doc, a.sheetId);
  const s = sheets.find((x) => x.id === a.sheet);
  if (!s) return { data: null, why: "The spreadsheet this chart reads was deleted." };
  const ri = [s.rows.indexOf(a.r0), s.rows.indexOf(a.r1)];
  const ci = [s.cols.indexOf(a.c0), s.cols.indexOf(a.c1)];
  if (ri.includes(-1) || ci.includes(-1)) return { data: null, why: "The range this chart reads was deleted. Pick a new one." };
  const [r0, r1] = [Math.min(...ri), Math.max(...ri)];
  const [c0, c1] = [Math.min(...ci), Math.max(...ci)];
  const shown = new Map<string, string>();
  try {
    if (m.engine) for (const [sid, r, c, t] of m.engine.compute(sheets)) if (sid === s.id) shown.set(`${r}:${c}`, t);
  } catch {
    /* a broken workbook shows its inputs */
  }
  const text = (r: string, c: string) => shown.get(`${r}:${c}`) ?? (s.cells[`${r}:${c}`]?.startsWith("=") ? "" : (s.cells[`${r}:${c}`] ?? ""));
  const grid: string[][] = [];
  for (let r = r0; r <= r1; r++) grid.push(Array.from({ length: c1 - c0 + 1 }, (_, j) => text(s.rows[r], s.cols[c0 + j])));
  return { data: fromGrid(grid), a1: rangeA1(r0, c0, r1, c1) };
}

/** A chart of a database: its rows grouped by a field, counted or summed. */
export function readDbChart(m: ChartMods, dbDoc: Y.Doc, a: ChartAttrs, users: BlockEnv["users"]): ChartRead {
  const map = m.db.getDbMap(dbDoc, a.dbId);
  if (!map) return { data: null, why: "The database this chart reads was deleted." };
  const db = m.db.readDb(a.dbId, map);
  const g = db.fields.find((f) => f.id === a.groupBy);
  const vf = db.fields.find((f) => f.id === a.field);
  const agg: Agg = AGGS.includes(a.agg) ? a.agg : "count";
  if (!g) return { data: null, why: "Pick a field to group by.", fields: db.fields, dbName: db.name };
  const items = db.rows.map((r) => {
    const v = vf ? r.v[vf.id] : null;
    return { key: m.db.cellToText(g, r.v[g.id], users), value: typeof v === "number" ? v : parseNum(String(v ?? "")) };
  });
  const data = fromGroups(items, agg === "count" || vf ? agg : "count", vf?.name ?? "");
  return { data: { ...data, catLabel: g.name }, fields: db.fields, dbName: db.name };
}

/** What a chart block reads, by its source. */
export function readChart(m: ChartMods, doc: Y.Doc, a: ChartAttrs, users: BlockEnv["users"]): ChartRead {
  if (a.src === "sheet") return readSheetChart(m, doc, a);
  if (a.src === "db") return readDbChart(m, doc, a, users);
  return { data: null, why: "Pick a spreadsheet range or a database." };
}

/** The title shown (and exported): the chart's own, else "Total by Category", else the database. */
export function autoTitle(a: ChartAttrs, r: ChartRead): string {
  if (a.title.trim()) return a.title.trim();
  const d = r.data;
  if (d?.catLabel && d.series.length === 1) return `${d.series[0].name} by ${d.catLabel}`;
  return r.dbName || "Chart";
}

/** Calls `fn` (once a frame) when the document's sheets or databases change. Returns the unsubscribe. */
export function observeChartSources(doc: Y.Doc, fn: () => void): () => void {
  let raf = 0;
  const kick = () => {
    if (raf) return;
    raf = requestAnimationFrame(() => ((raf = 0), fn()));
  };
  const roots = [doc.getMap("sheets"), doc.getMap("databases")];
  roots.forEach((r) => r.observeDeep(kick));
  return () => {
    roots.forEach((r) => r.unobserveDeep(kick));
    cancelAnimationFrame(raf);
  };
}
