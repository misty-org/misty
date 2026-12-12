// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// docs/23 FC-10: "Import…" in the slash menu. The host sets the formats this person may import
// (`importStore`) and opens its own import dialog when `importOpenStore` changes.
import type { Role } from "../../shared";
import { createStore } from "./store";

export type ImportFormat = "md" | "html" | "csv" | "drawio" | "excalidraw" | "xlsx" | "ods";
const KNOWN: ImportFormat[] = ["md", "html", "csv", "drawio", "excalidraw", "xlsx", "ods"];
/** Diagram files (DGM-15). */
export const DIAGRAM_FORMATS: ImportFormat[] = ["drawio", "excalidraw"];
/** Spreadsheet files (SHEET-08). */
export const SHEET_FORMATS: ImportFormat[] = ["xlsx", "ods"];

/** The formats this person may import, from what the host offers; none for anyone who can't edit. */
export function importFormats(offered: unknown, role: Role): ImportFormat[] {
  if (role !== "edit") return [];
  return Array.isArray(offered) ? offered.filter((x): x is ImportFormat => KNOWN.includes(x as ImportFormat)) : [];
}

export const importStore = createStore<{ formats: ImportFormat[] }>({ formats: [] });
/** Bumped to open the import dialog. */
export const importOpenStore = createStore(0);
export const openImport = () => importOpenStore.set(importOpenStore.get() + 1);
