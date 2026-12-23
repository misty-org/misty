import type { FileKind } from "@misty/ui-native";

const extensionOf = (name: string) => /\.([^.]+)$/.exec(name)?.[1]?.toLowerCase() ?? "";

const kinds: Record<string, FileKind> = {
  docx: "docs", doc: "docs", odt: "docs", rtf: "docs",
  canvas: "canvas",
  excalidraw: "whiteboard", board: "whiteboard", whiteboard: "whiteboard",
  xlsx: "sheets", xlsm: "sheets", ods: "sheets", csv: "sheets", tsv: "sheets",
  pptx: "slides", ppsx: "slides", potx: "slides",
  mp4: "video", mov: "video", m4v: "video",
  png: "image", jpg: "image", jpeg: "image", gif: "image", webp: "image", heic: "image",
  md: "note", markdown: "note", txt: "note",
};

export const kindOf = (name: string): FileKind => kinds[extensionOf(name)] ?? "file";

const names: Record<FileKind, string> = {
  docs: "Doc", canvas: "Canvas", whiteboard: "Whiteboard", sheets: "Sheet", slides: "Slides", video: "Video", image: "Image", note: "Note", file: "File",
};

export const kindName = (name: string) => (extensionOf(name) === "pdf" ? "PDF" : names[kindOf(name)]);

/** What a file's contents are shown with. */
export type Shown = "docs" | "sheets" | "slides" | "pdf" | "image" | "video" | "markdown" | "text" | "canvas" | "whiteboard" | "none";

const opened: Record<string, Shown> = {
  docx: "docs",
  xlsx: "sheets", xlsm: "sheets", csv: "sheets", tsv: "sheets",
  pptx: "slides", ppsx: "slides", potx: "slides",
  pdf: "pdf",
  mp3: "video", m4a: "video", wav: "video",
  md: "markdown", markdown: "markdown",
  txt: "text", json: "text", yaml: "text", yml: "text", xml: "text", log: "text", html: "text",
};

export function shownWith(name: string): Shown {
  const kind = kindOf(name);
  if (kind === "canvas" || kind === "whiteboard") return kind;
  return opened[extensionOf(name)] ?? (kind === "image" || kind === "video" ? kind : "none");
}

const own = /\.(docx|doc|odt|rtf|canvas|excalidraw|board|whiteboard|xlsx|xlsm|ods|pptx|ppsx|potx|md|markdown)$/i;

/** A file's name as people read it. What Misty makes itself drops its extension. */
export const titleOf = (name: string) => name.replace(own, "") || name;

/** A new title with the extension the file had. */
export function renamed(name: string, title: string) {
  const next = title.trim();
  const had = /\.[a-z][a-z0-9]*$/i.exec(name)?.[0] ?? "";
  // An extension that the title shows can be changed on purpose, but not lost.
  const changed = !own.test(name) && shownWith(next) !== "none";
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

export function sizeText(bytes: number) {
  if (bytes < 1000) return `${bytes} bytes`;
  return bytes < 1_000_000 ? `${Math.round(bytes / 1000)} KB` : `${(bytes / 1_000_000).toFixed(1)} MB`;
}

/** "Just now", "5m ago", "Yesterday" or "Dec 3", as the desktop's Library writes them. */
export function agoText(at: number) {
  const minutes = Math.floor((Date.now() - at) / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days}d ago`;
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
