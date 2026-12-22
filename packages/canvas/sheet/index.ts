// The spreadsheet block's data model and engine (no views), under the document's `sheets` root.
export { loadSheetEngine, setEngineSource, EngineError, type EngineSheet, type SheetEngine, type Shown } from "./engine/engine";
export * from "./model";
export { createSheetFrom, linkOf, syncLinked, linkedEdits, HEADER_ROW, LINK_ORIGIN, type LinkedDb } from "./link";
export * from "./undo";
export { seedSheet, type SeededSheet } from "./seed";
export * as grid from "./grid/logic";
export * as rules from "./grid/rules";

/** Origin of a spreadsheet block's edits: its undo manager tracks it. */
export const SHEET_ORIGIN = "misty-canvas-sheet";

/** The parts of y-protocols' Awareness a spreadsheet view uses (peer selections, SHEET-05). */
export interface AwarenessLike {
  clientID: number;
  getStates(): Map<number, Record<string, unknown>>;
  getLocalState(): Record<string, unknown> | null;
  setLocalStateField(k: string, v: unknown): void;
  on(e: "change", f: () => void): void;
  off(e: "change", f: () => void): void;
}
