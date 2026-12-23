import { invoke } from "@tauri-apps/api/core";

export interface DocPageSize {
  widthTwip: number;
  heightTwip: number;
}

export interface DocRulerState {
  widthTwip: number;
  marginStartTwip: number;
  marginEndTwip: number;
  startTwip: number;
  endTwip: number;
  firstLineTwip: number;
  hangingTwip: number;
}

export interface DocRect {
  page: number; // 1-based
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface DocCaretState {
  node: string;
  offset: number;
  rect: DocRect | null;
}

export interface DocFormatState {
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  font: string;
  fontMixed: boolean;
  sizePoints: number;
  sizeMixed: boolean;
  color: string;
  colorMixed: boolean;
  highlight: string;
  highlightMixed: boolean;
  superscript: boolean;
  subscript: boolean;
  alignment: string;
  style: string;
  listStyle: string;
}

export interface DocStatsState {
  words: number;
  characters: number;
  charactersWithSpaces: number;
  paragraphs: number;
  pages: number;
}

export interface DocOutlineEntry {
  level: number;
  node: string;
  collapsed: boolean;
  text: string;
}

export interface DocCommentEntry {
  id?: string;
  author?: string;
  text?: string;
  date?: string;
  resolved?: boolean;
  replies?: Array<{ id?: string; author?: string; text?: string; date?: string }>;
}

export interface DocRevisionEntry {
  id?: string;
  kind?: string;
  author?: string;
  date?: string;
  text?: string;
}

export interface DocSnapshot {
  pageCount: number;
  inTable: boolean;
  tableStyles: string[];
  painterActive: boolean;
  tabStops: Array<{ positionTwips: number; alignCode: number }>;
  selectedObject: { id: string; wrap: string; rect: DocRect } | null;
  pageSizes: DocPageSize[];
  ruler: DocRulerState;
  caret: DocCaretState;
  anchor: { node: string; offset: number };
  collapsed: boolean;
  selectionRects: DocRect[];
  format: DocFormatState;
  stats: DocStatsState;
  canUndo: boolean;
  canRedo: boolean;
  trackChanges: boolean;
  formattingMarks: { any?: boolean };
  pageSetup: Record<string, unknown>;
  outline: DocOutlineEntry[];
  comments: DocCommentEntry[];
  revisions: DocRevisionEntry[];
  properties: Record<string, unknown>;
  styles: string[];
  revision: number;
}

export interface DocOpenResult {
  sessionId: string;
  snapshot: DocSnapshot;
}

export interface DocActionResult {
  snapshot: DocSnapshot;
  dirtyPages: number[];
  extra?: Record<string, unknown>;
}

export function docsOpen(bytes: Uint8Array | null, author?: string): Promise<DocOpenResult> {
  return invoke<DocOpenResult>("docs_open", {
    bytes: bytes && bytes.length > 0 ? Array.from(bytes) : null,
    author: author ?? null,
  });
}

export function docsClose(sessionId: string): Promise<void> {
  return invoke<void>("docs_close", { sessionId });
}

export function docsSnapshot(sessionId: string): Promise<DocSnapshot> {
  return invoke<DocSnapshot>("docs_snapshot", { sessionId });
}

export function docsAction(
  sessionId: string,
  action: string,
  payload?: Record<string, unknown>,
): Promise<DocActionResult> {
  return invoke<DocActionResult>("docs_action", {
    sessionId,
    action,
    payload: payload ?? {},
  });
}

export function docsUndo(sessionId: string): Promise<DocActionResult> {
  return invoke<DocActionResult>("docs_undo", { sessionId });
}

export function docsRedo(sessionId: string): Promise<DocActionResult> {
  return invoke<DocActionResult>("docs_redo", { sessionId });
}

export async function docsExport(sessionId: string, format: string): Promise<Uint8Array> {
  const bytes = await invoke<ArrayBuffer | number[]>("docs_export", { sessionId, format });
  return bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : new Uint8Array(bytes);
}

export async function createBlankDocxBytes(): Promise<Uint8Array> {
  const opened = await docsOpen(null);
  try {
    return await docsExport(opened.sessionId, "docx");
  } finally {
    void docsClose(opened.sessionId);
  }
}
