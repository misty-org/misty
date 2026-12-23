import { extensionOf, fileKind, fileKindNames, hidesExtension, type FileKind } from "@misty/work/files/file_kinds";

export { agoText, fileTitle as titleOf, formatBytes as sizeText } from "@misty/work/files/file_kinds";

export const kindOf = (name: string): FileKind => fileKind(name);

export const kindName = (name: string) => (extensionOf(name) === "pdf" ? "PDF" : fileKindNames[kindOf(name)]);

/** What a file's contents are shown with. */
export type Shown = "docs" | "sheets" | "slides" | "pdf" | "image" | "video" | "markdown" | "text" | "canvas" | "whiteboard" | "none";

const opened: Record<string, Shown> = {
  docx: "docs",
  xlsx: "sheets", xlsm: "sheets", csv: "sheets", tsv: "sheets",
  pptx: "slides", ppsx: "slides", potx: "slides",
  pdf: "pdf",
  mp3: "video", m4a: "video", wav: "video",
  md: "markdown", markdown: "markdown",
  // Neither opens on a phone.
  svg: "none", webm: "none",
  txt: "text", json: "text", yaml: "text", yml: "text", xml: "text", log: "text", html: "text",
};

export function shownWith(name: string): Shown {
  const kind = kindOf(name);
  if (kind === "canvas" || kind === "whiteboard") return kind;
  return opened[extensionOf(name)] ?? (kind === "image" || kind === "video" ? kind : "none");
}

/** A new title with the extension the file had. */
export function renamed(name: string, title: string) {
  const next = title.trim();
  const had = /\.[a-z][a-z0-9]*$/i.exec(name)?.[0] ?? "";
  // An extension that the title shows can be changed on purpose, but not lost.
  const changed = !hidesExtension(name) && shownWith(next) !== "none";
  return changed || next.toLowerCase().endsWith(had.toLowerCase()) ? next : next + had;
}

/** The kinds a list can be narrowed to. */
export const filters = [
  { value: "docs", label: "Docs" },
  { value: "sheets", label: "Sheets" },
  { value: "slides", label: "Slides" },
  { value: "boards", label: "Boards" },
  { value: "media", label: "Media" },
  { value: "file", label: "Other files" },
] as const;
export type LibraryFilter = (typeof filters)[number]["value"];

export function filterOf(name: string): LibraryFilter {
  const kind = kindOf(name);
  if (kind === "canvas" || kind === "whiteboard") return "boards";
  if (kind === "image" || kind === "video") return "media";
  return kind === "note" ? "file" : kind;
}
