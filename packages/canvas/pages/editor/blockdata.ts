// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// The database, board and spreadsheet models stay out of the initial bundle (docs/02 §7).
// Everything that needs them goes through these loaders; nothing in the entry graph may import
// them statically (type-only imports are fine).
import type * as Database from "../../database";
import type * as Board from "../../board";
import type * as Sheet from "../../sheet";

let db: Promise<typeof Database> | null = null;
let board: Promise<typeof Board> | null = null;

// A failed load is forgotten so the next attempt fetches again (placeholder retry, ADR-076).
export const loadDatabase = () => (db ??= import("../../database").catch((e) => ((db = null), Promise.reject(e))));
export const loadBoard = () => (board ??= import("../../board").catch((e) => ((board = null), Promise.reject(e))));
let sheet: Promise<typeof Sheet> | null = null;
/** The Spreadsheet block (SHEET-04): its model; its WASM engine loads on first use (`loadSheetEngine`). */
export const loadSheet = () => (sheet ??= import("../../sheet").catch((e) => ((sheet = null), Promise.reject(e))));

export interface BlockData {
  createDatabase: typeof Database.createDatabase;
  importCsvToDatabase: typeof Database.importCsvToDatabase;
  createBoard: typeof Board.createBoard;
}

export async function loadBlockData(): Promise<BlockData> {
  const [d, b] = await Promise.all([loadDatabase(), loadBoard()]);
  return { createDatabase: d.createDatabase, importCsvToDatabase: d.importCsvToDatabase, createBoard: b.createBoard };
}
