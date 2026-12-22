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

export async function createBlankXlsxBytes(): Promise<Uint8Array> {
  const opened = await sheetsOpen(null);
  try {
    return await sheetsExport(opened.sessionId, "xlsx");
  } finally {
    void sheetsClose(opened.sessionId);
  }
}
