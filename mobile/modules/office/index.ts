import { requireNativeModule } from "expo";

type Native = {
  call(ask: string): Promise<string>;
  pdfPages(path: string): Promise<[number, number][]>;
  drawPdfPage(path: string, index: number, width: number, to: string): Promise<void>;
};

const native = requireNativeModule<Native>("MistyOffice");

export type OfficeKind = "docs" | "sheets" | "slides";

type History = { canUndo: boolean; canRedo: boolean; revision: number };

/** A table wider than the reading column. It is drawn whole, to scroll sideways over its page. */
export type WideTable = { table: string; topTwip: number; heightTwip: number; scrollWidthTwip: number };
export type DocPage = { width: number; height: number; wideTables: WideTable[] };

/** Sizes are in twips, 1440 to the inch. While reading, a page is a stretch of one long column. */
export type DocInfo = History & {
  pages: DocPage[];
  /** Its headings, with the page each is on, counted from 1, and how far down it. */
  outline: { level: number; page: number; y: number; text: string }[];
  reading: boolean;
  words: number;
};
export type SheetInfo = History & { sheets: { index: number; name: string }[] };
export type SlidesInfo = History & { width: number; height: number; slides: { notes: string; hidden: boolean }[] };
export type Place = { page: number; x: number; y: number; width: number; height: number };
export type WritingFormat = { bold: boolean; italic: boolean; underline: boolean; strike: boolean; size: number; align: string; list: string };
/** Where writing in a doc goes on. Its places are in twips, on pages counted from 1. */
export type DocWriting = {
  /** The paragraph the caret is in, and its words. */
  node: string;
  text: string;
  /** What is selected of it. Without a start, the selection began in another paragraph. */
  start: number | null;
  end: number;
  caret: Place | null;
  selected: Place[];
  /** A picture or shape that is selected instead of words. */
  object: Place | null;
  inTable: boolean;
  link: string | null;
  format: WritingFormat & { color: string; highlight: string; style: string };
};

/** A thing on a slide. Its place is in EMU, 914,400 to the inch. */
export type SlideShape = {
  node: number;
  part: number;
  kind: "shape" | "picture" | "table" | "chart" | "group";
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
  /** How much is written in it. Absent for what can't be written in. */
  length: number | null;
  placeholder: boolean;
  keepAspect: boolean;
  canMove: boolean;
  canResize: boolean;
  /** Where its lines are, as parts of its width and height, and the words in each cell. */
  table: { cols: number[]; rows: number[]; cells: string[][] } | null;
};
export type SlideParts = { shapes: SlideShape[]; layout: number | null; layouts: { id: number; name: string }[] };
/** The words in a shape. Places in them count characters, not the units JavaScript counts. */
export type SlideWords = {
  text: string;
  start: number;
  end: number;
  /** The caret's two ends, as x, y, x, y in EMU. */
  caret: [number, number, number, number] | null;
  /** What is selected, eight numbers to a line: its corners as x and y in EMU, clockwise from its start. */
  selected: number[];
  format: WritingFormat & { bullet: string };
};
export type OfficeInfo = { docs: DocInfo; sheets: SheetInfo; slides: SlidesInfo };

/** Where every row and column of a sheet starts, in points, ending with where the last one stops. */
export type SheetGrid = {
  rows: number[];
  cols: number[];
  usedRows: number;
  usedCols: number;
  frozenRows: number;
  frozenCols: number;
  filtered: boolean;
};
export type CellStyle = {
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  wrap: boolean;
  fontSize: number | null;
  fontColor: string | null;
  fillColor: string | null;
  align: string | null;
  numberFormat: string | null;
};
export type SheetCell = {
  row: number;
  col: number;
  endRow: number;
  endCol: number;
  display: string;
  input: string;
  formula: boolean;
  style: CellStyle | null;
};

/** What an edit gives back. A doc also says which pages to draw again, counted from 0, and where writing goes on. */
export type Acted<Kind extends OfficeKind> = { info: OfficeInfo[Kind]; extra: unknown } & (Kind extends "docs"
  ? { dirtyPages: number[]; writing: DocWriting }
  : unknown);

/** Rust and PDFKit take a path, not an address. */
export const pathOf = (uri: string) => decodeURIComponent(uri.replace(/^file:\/\//, ""));

async function ask<Answer>(request: Record<string, unknown>): Promise<Answer> {
  const answer = JSON.parse(await native.call(JSON.stringify(request))) as { ok: Answer } | { error: string };
  if ("error" in answer) throw new Error(answer.error);
  return answer.ok;
}

/**
 * A file open in its engine, the same one the desktop edits with. `act` takes the desktop's actions,
 * such as "insertText" or "setCells". Files come and go by address, so no bytes pass through here.
 */
export class OfficeFile<Kind extends OfficeKind = OfficeKind> {
  private constructor(
    readonly kind: Kind,
    readonly session: string,
    /** What it held when it opened. */
    readonly opened: OfficeInfo[Kind],
  ) {}

  /** Opens the file at `uri`, or a new one without it. */
  static async open<Kind extends OfficeKind>(kind: Kind, uri?: string, name?: string): Promise<OfficeFile<Kind>> {
    const { session, info } = await ask<{ session: string; info: OfficeInfo[Kind] }>({ do: "open", kind, path: uri && pathOf(uri), name });
    return new OfficeFile(kind, session, info);
  }

  private ask<Answer>(what: string, more: Record<string, unknown> = {}) {
    return ask<Answer>({ ...more, do: what, kind: this.kind, session: this.session });
  }

  close = () => this.ask<null>("close");
  undo = () => this.ask<OfficeInfo[Kind]>("undo");
  redo = () => this.ask<OfficeInfo[Kind]>("redo");
  act = (action: string, payload?: Record<string, unknown>) =>
    this.ask<Acted<Kind>>("act", { action, payload });
  save = (format: string, uri: string) => this.ask<{ size: number }>("save", { format, to: pathOf(uri) });

  /** Draws a doc's page or a slide, counted from 0, `width` pixels wide. */
  drawPage = (index: number, width: number, uri: string) =>
    this.ask<{ size: number }>("draw", { index, width: Math.round(width), to: pathOf(uri) });
}

/** Lays a doc out as one column to read, in twips. Without `column` it shows its own pages again. */
export const layOutDoc = (doc: OfficeFile<"docs">, column?: { width: number; height: number; gutter: number }) =>
  ask<DocInfo>({ do: "layOut", kind: "docs", session: doc.session, width: 0, height: 0, gutter: 0, ...column });

/** Draws one of a page's wide tables whole. `width` is what the page itself is drawn with. */
export const drawDocTable = (doc: OfficeFile<"docs">, index: number, table: string, width: number, uri: string) =>
  ask<{ size: number }>({ do: "draw", kind: "docs", session: doc.session, index, table, width: Math.round(width), to: pathOf(uri) });

/** The link at a point on a page counted from 1, in twips. */
export const docLinkAt = (doc: OfficeFile<"docs">, page: number, x: number, y: number) =>
  ask<{ url?: string; page?: number } | null>({ do: "linkAt", kind: "docs", session: doc.session, page, x, y });

export const docWriting = (doc: OfficeFile<"docs">) => ask<DocWriting>({ do: "writing", kind: "docs", session: doc.session });
/** The paragraph styles a doc has. */
export const docStyles = (doc: OfficeFile<"docs">) => ask<string[]>({ do: "styles", kind: "docs", session: doc.session });

export const slideParts = (deck: OfficeFile<"slides">, index: number) => ask<SlideParts>({ do: "slide", kind: "slides", session: deck.session, index });
export const slideWords = (deck: OfficeFile<"slides">, index: number, node: number, start: number, end: number) =>
  ask<SlideWords>({ do: "words", kind: "slides", session: deck.session, index, node, start, end });

export const sheetGrid = (book: OfficeFile<"sheets">, sheet: number) => ask<SheetGrid>({ do: "grid", kind: "sheets", session: book.session, sheet });

export const sheetCell = (book: OfficeFile<"sheets">, sheet: number, row: number, col: number) =>
  ask<SheetCell>({ do: "cell", kind: "sheets", session: book.session, sheet, row, col });

/** Draws part of a sheet, given in points, with `scale` pixels to the point. */
export const drawSheet = (
  book: OfficeFile<"sheets">,
  sheet: number,
  area: { x: number; y: number; width: number; height: number },
  scale: number,
  uri: string,
) => ask<{ size: number }>({ ...area, do: "draw", kind: "sheets", session: book.session, index: sheet, scale, to: pathOf(uri) });

export const pdfPages = (uri: string) => native.pdfPages(pathOf(uri));
export const drawPdfPage = (uri: string, index: number, width: number, to: string) =>
  native.drawPdfPage(pathOf(uri), index, Math.round(width), pathOf(to));
