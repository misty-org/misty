import { invoke } from "@tauri-apps/api/core";

export interface SheetTabMeta {
  index: number;
  name: string;
  tabColor: string | null;
  hidden: boolean;
  rowCount: number;
  colCount: number;
}

export interface SheetBorderEdge {
  style: string;
  color: string | null;
}

export interface SheetCellStyle {
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  fontName: string | null;
  fontSize: number | null;
  fontColor: string | null;
  fillColor: string | null;
  align: string | null;
  valign: string | null;
  wrap: boolean;
  rotation: number;
  indent: number;
  numberFormat: string | null;
  locked: boolean | null;
  formulaHidden: boolean | null;
  borders: {
    top: SheetBorderEdge | null;
    right: SheetBorderEdge | null;
    bottom: SheetBorderEdge | null;
    left: SheetBorderEdge | null;
  } | null;
}

export interface SheetCellCfEffect {
  fill: string | null;
  fontColor: string | null;
  bold: boolean;
  dataBar: {
    color: string;
    fraction: number;
  } | null;
}

export interface SheetCellData {
  row: number;
  col: number;
  display: string;
  input: string;
  rawType: "empty" | "number" | "bool" | "string" | "error";
  numValue: number | null;
  isFormula: boolean;
  style: SheetCellStyle | null;
  cf: SheetCellCfEffect | null;
}

export interface SheetMerge {
  r1: number;
  c1: number;
  r2: number;
  c2: number;
}

export interface SheetCommentReply {
  author: string | null;
  text: string;
  created: string | null;
}

export interface SheetCommentEntry {
  row: number;
  col: number;
  author: string | null;
  text: string;
  created: string | null;
  resolved: boolean;
  isNote: boolean;
  replies: SheetCommentReply[];
}

export interface SheetHyperlinkEntry {
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  target: string | null;
  location: string | null;
  tooltip: string | null;
}

export interface SheetDefinedName {
  name: string;
  sheet: number | null;
  formula: string;
  comment: string | null;
}

export interface SheetAutoFilter {
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  filteredCols: number[];
}

export interface SheetTableEntry {
  id: number;
  name: string;
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  headerRowCount: number;
  totalsRowCount: number;
  style: string;
  columns: string[];
  filteredCols: number[];
}

export interface SheetCfRuleEntry {
  index: number;
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  ruleType: string;
  summary: string;
  fill: string | null;
  fontColor: string | null;
  bold: boolean;
  priority: number;
  stopIfTrue: boolean;
}

export interface SheetValidationEntry {
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  kind: string;
  operator: string;
  formula1: string;
  formula2: string;
  values: string[];
  allowBlank: boolean;
  errorStyle: string;
  hideDropdown: boolean;
  errorTitle: string;
  errorText: string;
  promptTitle: string;
  promptText: string;
}

export interface SheetChartSeries {
  name: string;
  catRef: string | null;
  valRef: string;
  categories: string[];
  values: Array<number | null>;
  xValues: Array<number | null>;
}

export interface SheetChartEntry {
  id: number;
  index: number;
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  title: string;
  kind: "column" | "bar" | "line" | "area" | "pie" | "doughnut" | "scatter" | string;
  grouping: string | null;
  legend: string | null;
  xTitle: string;
  yTitle: string;
  series: SheetChartSeries[];
}

export interface SheetPivotValueSpec {
  field: number;
  aggregate: string;
  caption: string;
}

export interface SheetPivotEntry {
  id: number;
  index: number;
  name: string;
  sourceSheet: number;
  sourceR1: number;
  sourceC1: number;
  sourceR2: number;
  sourceC2: number;
  anchorRow: number;
  anchorCol: number;
  output: SheetMerge | null;
  rowGrandTotals: boolean;
  colGrandTotals: boolean;
  fields: string[];
  rows: number[];
  cols: number[];
  values: SheetPivotValueSpec[];
}

export interface SheetPrintSetup {
  orientation: "portrait" | "landscape" | string;
  paperSize: "letter" | "legal" | "a3" | "a4" | "a5" | string;
  margins: {
    top: number;
    bottom: number;
    left: number;
    right: number;
  };
  fitToWidth: number;
  fitToHeight: number;
  scale: number;
  printGridlines: boolean;
  printHeadings: boolean;
  printArea: string | null;
  printTitles: string | null;
  rowBreaks: number[];
  colBreaks: number[];
}

export interface SheetProtectionInfo {
  hasPassword: boolean;
  allowed: string[];
}

export interface SheetViewState {
  frozenRows: number;
  frozenCols: number;
  hideGridlines: boolean;
  hideHeaders: boolean;
  showFormulas: boolean;
  zoom: number;
}

export interface SheetTraceArrow {
  fromRow: number;
  fromCol: number;
  fromR2?: number;
  fromC2?: number;
  toRow: number;
  toCol: number;
  kind: "precedent" | "dependent";
}

export interface SheetFunctionInfo {
  name: string;
  sig: string;
}

export interface SheetColumnStats {
  totalCells: number;
  nonEmpty: number;
  empty: number;
  numericCount: number;
  uniqueCount: number;
  sum: number | null;
  mean: number | null;
  median: number | null;
  min: number | null;
  max: number | null;
  stdDev: number | null;
  topValues: Array<{ value: string; count: number }>;
}

export interface SheetSnapshot {
  activeSheet: number;
  sheets: SheetTabMeta[];
  cells: Record<string, SheetCellData>;
  merges: SheetMerge[];
  colWidths: Record<string, number>;
  rowHeights: Record<string, number>;
  hiddenRows: number[];
  hiddenCols: number[];
  filterHiddenRows: number[];
  personalHiddenRows: number[];
  allHiddenRows: number[];
  hasPersonalView: boolean;
  rowOutlineLevels: Record<string, number>;
  colOutlineLevels: Record<string, number>;
  collapsedRows: number[];
  collapsedCols: number[];
  view: SheetViewState;
  comments: SheetCommentEntry[];
  hyperlinks: SheetHyperlinkEntry[];
  definedNames: SheetDefinedName[];
  autoFilter: SheetAutoFilter | null;
  tables: SheetTableEntry[];
  conditionalFormats: SheetCfRuleEntry[];
  validations: SheetValidationEntry[];
  charts: SheetChartEntry[];
  pivots: SheetPivotEntry[];
  printSetup: SheetPrintSetup;
  protected: boolean;
  protection: SheetProtectionInfo | null;
  hasClipboard: boolean;
  clipboardCut: boolean;
  hasVba: boolean;
  maxRow: number;
  maxCol: number;
  calcMode: "automatic" | "manual";
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
  revision: number;
  properties: {
    title: string | null;
    author: string | null;
    subject: string | null;
    keywords: string | null;
    description: string | null;
  };
}

export interface SheetOpenResult {
  sessionId: string;
  snapshot: SheetSnapshot;
}

export interface SheetActionResult {
  snapshot: SheetSnapshot;
  extra?: Record<string, unknown> | null;
}

export const isOfficeSheet = (artifact: { name: string }) =>
  /\.(xlsx|xlsm|ods|csv|tsv|psv)$/i.test(artifact.name);

export const opensInSheets = (artifact: { name: string }) =>
  /\.(xlsx|xlsm|ods|csv|tsv|psv|sheet)$/i.test(artifact.name);

export function colLabel(col: number): string {
  let n = col + 1;
  let out = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    out = String.fromCharCode(65 + rem) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out;
}

export function cellRefName(row: number, col: number): string {
  return `${colLabel(col)}${row + 1}`;
}

export function rangeRefName(r1: number, c1: number, r2: number, c2: number): string {
  const a = cellRefName(Math.min(r1, r2), Math.min(c1, c2));
  const b = cellRefName(Math.max(r1, r2), Math.max(c1, c2));
  return a === b ? a : `${a}:${b}`;
}

export function parseCellRef(text: string): { row: number; col: number } | null {
  const m = text
    .trim()
    .toUpperCase()
    .match(/^\$?([A-Z]{1,3})\$?(\d{1,7})$/);
  if (!m) return null;
  let col = 0;
  for (const ch of m[1]!) col = col * 26 + (ch.charCodeAt(0) - 64);
  const row = Number.parseInt(m[2]!, 10);
  if (!Number.isFinite(row) || row < 1 || col < 1) return null;
  return { row: row - 1, col: col - 1 };
}

export function sheetsOpen(
  bytes: Uint8Array | null,
  filename?: string,
  author?: string,
): Promise<SheetOpenResult> {
  return invoke<SheetOpenResult>("sheets_open", {
    bytes: bytes && bytes.length > 0 ? Array.from(bytes) : null,
    filename: filename ?? null,
    author: author ?? null,
  });
}

export function sheetsClose(sessionId: string): Promise<void> {
  return invoke<void>("sheets_close", { sessionId });
}

export function sheetsSnapshot(sessionId: string): Promise<SheetSnapshot> {
  return invoke<SheetSnapshot>("sheets_snapshot", { sessionId });
}

export function sheetsAction(
  sessionId: string,
  action: string,
  payload?: Record<string, unknown>,
): Promise<SheetActionResult> {
  return invoke<SheetActionResult>("sheets_action", {
    sessionId,
    action,
    payload: payload ?? {},
  });
}

export function sheetsUndo(sessionId: string): Promise<SheetActionResult> {
  return invoke<SheetActionResult>("sheets_undo", { sessionId });
}

export function sheetsRedo(sessionId: string): Promise<SheetActionResult> {
  return invoke<SheetActionResult>("sheets_redo", { sessionId });
}

export async function sheetsExport(sessionId: string, format: string): Promise<Uint8Array> {
  const bytes = await invoke<ArrayBuffer | number[]>("sheets_export", { sessionId, format });
  return bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : new Uint8Array(bytes);
}

export const SHEETS_MIME_FOR: Record<string, string> = {
  xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  xlsm: "application/vnd.ms-excel.sheet.macroEnabled.12",
  ods: "application/vnd.oasis.opendocument.spreadsheet",
  csv: "text/csv",
  tsv: "text/tab-separated-values",
  psv: "text/plain",
  pdf: "application/pdf",
};

export function downloadSheetBytes(name: string, bytes: Uint8Array, mime: string) {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const url = URL.createObjectURL(new Blob([copy], { type: mime }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.rel = "noopener";
  a.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

export interface RichClipboardCell {
  dRow: number;
  dCol: number;
  text: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
  fontColor?: string;
  fillColor?: string;
  align?: string;
}

function cssColorToHex(raw: string | null | undefined): string | undefined {
  if (!raw) return undefined;
  const trimmed = raw.trim();
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) return trimmed.slice(1).toUpperCase();
  if (/^#[0-9a-fA-F]{3}$/.test(trimmed)) {
    const [, a, b, c] = trimmed;
    return `${a}${a}${b}${b}${c}${c}`.toUpperCase();
  }
  const rgb = trimmed.match(/^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i);
  if (rgb) {
    const hex = [rgb[1], rgb[2], rgb[3]]
      .map((n) =>
        Math.max(0, Math.min(255, Number(n)))
          .toString(16)
          .padStart(2, "0"),
      )
      .join("")
      .toUpperCase();
    return hex;
  }
  return undefined;
}

export function parseClipboardHtmlTable(html: string): RichClipboardCell[] | null {
  if (!html || !html.toLowerCase().includes("<table")) return null;
  try {
    const doc = new DOMParser().parseFromString(html, "text/html");
    const rows = Array.from(doc.querySelectorAll("tr"));
    if (rows.length === 0) return null;
    const out: RichClipboardCell[] = [];
    rows.forEach((tr, rIdx) => {
      const cells = Array.from(tr.querySelectorAll("td, th"));
      cells.forEach((td, cIdx) => {
        const el = td as HTMLElement;
        const text = (el.textContent ?? "").replace(/\r?\n/g, " ").trim();
        const fw = el.style.fontWeight;
        const bold =
          fw === "bold" ||
          Number(fw) >= 600 ||
          el.tagName === "TH" ||
          Boolean(el.querySelector("b, strong"));
        const italic = el.style.fontStyle === "italic" || Boolean(el.querySelector("i, em"));
        const tdLine = el.style.textDecoration || "";
        const underline = tdLine.includes("underline") || Boolean(el.querySelector("u"));
        const strike =
          tdLine.includes("line-through") || Boolean(el.querySelector("s, strike, del"));
        const fontColor = cssColorToHex(el.style.color);
        const fillColor = cssColorToHex(el.style.backgroundColor);
        const rawAlign = (el.style.textAlign || el.getAttribute("align") || "").toLowerCase();
        const align =
          rawAlign === "left" || rawAlign === "center" || rawAlign === "right"
            ? rawAlign
            : undefined;
        out.push({
          dRow: rIdx,
          dCol: cIdx,
          text,
          ...(bold ? { bold } : {}),
          ...(italic ? { italic } : {}),
          ...(underline ? { underline } : {}),
          ...(strike ? { strike } : {}),
          ...(fontColor ? { fontColor } : {}),
          ...(fillColor && fillColor !== "FFFFFF" && fillColor !== "000000" ? { fillColor } : {}),
          ...(align ? { align } : {}),
        });
      });
    });
    return out.length > 0 ? out : null;
  } catch {
    return null;
  }
}

export async function createBlankXlsxBytes(): Promise<Uint8Array> {
  const opened = await sheetsOpen(null);
  try {
    return await sheetsExport(opened.sessionId, "xlsx");
  } finally {
    void sheetsClose(opened.sessionId);
  }
}
