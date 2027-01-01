/** What a file is drawn as wherever Misty lists files, by Misty UI's names: `page` is a Note, and
 *  `note` a text file. */
export type FileKind =
  | "notebook"
  | "page"
  | "docs"
  | "whiteboard"
  | "sheets"
  | "slides"
  | "video"
  | "image"
  | "note"
  | "file";

/** A name's extension in lower case, or "" for a name without one, such as ".hidden". */
export function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? name.slice(dot + 1).toLowerCase() : "";
}

/** Whether a file's first bytes are a PDF's, whatever it is called. Documents that were once edited as PDFs kept
 *  their old name. */
export const isPdf = (bytes: Uint8Array) =>
  [0x25, 0x50, 0x44, 0x46, 0x2d].every((byte, at) => bytes[at] === byte);

const written: Record<string, FileKind> = {
  docx: "docs",
  doc: "docs",
  odt: "docs",
  rtf: "docs",
  notebook: "notebook",
  page: "page",
  excalidraw: "whiteboard",
  board: "whiteboard",
  whiteboard: "whiteboard",
  xlsx: "sheets",
  xlsm: "sheets",
  ods: "sheets",
  csv: "sheets",
  tsv: "sheets",
  pptx: "slides",
  ppsx: "slides",
  potx: "slides",
};

const notes = new Set(["md", "markdown", "txt"]);

const types: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  heic: "image/heic",
  mp4: "video/mp4",
  m4v: "video/x-m4v",
  mov: "video/quicktime",
  webm: "video/webm",
  mp3: "audio/mpeg",
  wav: "audio/wav",
  m4a: "audio/mp4",
  ogg: "audio/ogg",
  pdf: "application/pdf",
  json: "application/json",
  csv: "text/csv",
  md: "text/markdown",
  txt: "text/plain",
  html: "text/html",
  zip: "application/zip",
};

/** A file's type as its name tells it. */
export const typeOfName = (name: string) => types[extensionOf(name)] ?? "application/octet-stream";

/** A file's kind from its name, and from its type where the name doesn't say. */
export function fileKind(name: string, type = typeOfName(name)): FileKind {
  const extension = extensionOf(name);
  const known = written[extension];
  if (known) return known;
  const [family] = type.toLowerCase().split("/");
  if (family === "video" || family === "image") return family;
  return notes.has(extension) ? "note" : "file";
}

export const fileKindNames: Record<FileKind, string> = {
  docs: "Doc",
  notebook: "Notebook",
  page: "Note",
  whiteboard: "Whiteboard",
  sheets: "Sheet",
  slides: "Slides",
  video: "Video",
  image: "Image",
  note: "Text",
  file: "File",
};

const titled =
  /\.(docx|doc|odt|rtf|notebook|page|excalidraw|board|whiteboard|xlsx|xlsm|ods|pptx|ppsx|potx|md|markdown)$/i;

/** Text that can be read as a Note. */
export const isMarkdownFile = (name: string) => /\.(?:md|markdown|mdx)$/i.test(name);

/** Whether people read this file's name without its extension. */
export const hidesExtension = (name: string) => titled.test(name);

/** A file's name as people read it. What Misty makes itself drops its extension. */
export const fileTitle = (name: string) => name.replace(titled, "").trim() || name;

export function formatBytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0 B";
  if (value >= 1_000_000_000)
    return `${(value / 1_000_000_000).toFixed(value >= 10_000_000_000 ? 0 : 1)} GB`;
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)} MB`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)} KB`;
  return `${value} B`;
}

/** When a file last changed: "Just now", "5m ago", "Yesterday" or "Dec 3". */
export function agoText(at: number, now = Date.now()): string {
  if (!Number.isFinite(at)) return "";
  const seconds = Math.round((now - at) / 1000);
  if (seconds < 60) return "Just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days}d ago`;
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
