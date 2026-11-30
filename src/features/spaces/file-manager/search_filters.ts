import { previewKind, type SearchNarrow } from "@/features/files";
import { mimeFromName } from "./file_mime";
import { itemShape, type FileItem } from "./model";

export type KindFilter = "any" | "folder" | "document" | "picture" | "video" | "audio" | "text";
export type SizeFilter = "any" | "small" | "medium" | "large" | "huge";
export type DateFilter = "any" | "today" | "week" | "month" | "year";
export type WhereFilter = "here" | "everywhere";
export type ByFilter = "words" | "meaning";

export interface FilesFilters {
  kind: KindFilter;
  size: SizeFilter;
  modified: DateFilter;
  where: WhereFilter;
  by: ByFilter;
  tags?: string[];
  transcribed?: boolean;
}

export const noFilters: FilesFilters = {
  kind: "any",
  size: "any",
  modified: "any",
  where: "here",
  by: "words",
};

export const kindOptions: { value: KindFilter; label: string }[] = [
  { value: "any", label: "Any kind" },
  { value: "folder", label: "Folders" },
  { value: "document", label: "Documents" },
  { value: "picture", label: "Pictures" },
  { value: "video", label: "Videos" },
  { value: "audio", label: "Audio" },
  { value: "text", label: "Text and code" },
];

export const sizeOptions: { value: SizeFilter; label: string }[] = [
  { value: "any", label: "Any size" },
  { value: "small", label: "Under 1 MB" },
  { value: "medium", label: "1 MB to 100 MB" },
  { value: "large", label: "100 MB to 1 GB" },
  { value: "huge", label: "Over 1 GB" },
];

export const dateOptions: { value: DateFilter; label: string }[] = [
  { value: "any", label: "Any time" },
  { value: "today", label: "Today" },
  { value: "week", label: "Past 7 days" },
  { value: "month", label: "Past 30 days" },
  { value: "year", label: "Past year" },
];

export const byOptions: { value: ByFilter; label: string }[] = [
  { value: "words", label: "Words" },
  { value: "meaning", label: "Meaning" },
];

export const whereOptions: { value: WhereFilter; label: string }[] = [
  { value: "here", label: "This folder" },
  { value: "everywhere", label: "Everywhere" },
];

const MB = 1024 * 1024;
const DAY = 24 * 60 * 60 * 1000;

function kindPasses(item: FileItem, kind: KindFilter) {
  if (kind === "any") return true;
  const folder = itemShape(item) === "folder";
  if (kind === "folder") return folder;
  if (folder) return false;
  const shown = previewKind(item.name, mimeFromName(item.name));
  if (kind === "picture") return shown === "image";
  if (kind === "video") return shown === "video";
  if (kind === "audio") return shown === "audio";
  if (kind === "text") return shown === "text";
  return shown === "pdf" || shown === "document";
}

function sizePasses(item: FileItem, size: SizeFilter) {
  if (size === "any") return true;
  if (itemShape(item) === "folder") return false;
  if (size === "small") return item.size < MB;
  if (size === "medium") return item.size >= MB && item.size < 100 * MB;
  if (size === "large") return item.size >= 100 * MB && item.size < 1024 * MB;
  return item.size >= 1024 * MB;
}

function datePasses(item: FileItem, modified: DateFilter, now: number) {
  if (modified === "any") return true;
  if (modified === "today") {
    const start = new Date(now);
    start.setHours(0, 0, 0, 0);
    return item.modifiedMs >= start.getTime();
  }
  const days = modified === "week" ? 7 : modified === "month" ? 30 : 365;
  return item.modifiedMs >= now - days * DAY;
}

export const filtering = (filters: FilesFilters) =>
  filters.kind !== "any" ||
  filters.size !== "any" ||
  filters.modified !== "any" ||
  Boolean(filters.tags?.length);

const EXTENSIONS: Partial<Record<KindFilter, string[]>> = {
  picture: [
    "jpg",
    "jpeg",
    "png",
    "gif",
    "webp",
    "heic",
    "heif",
    "tif",
    "tiff",
    "bmp",
    "avif",
    "svg",
    "raw",
    "dng",
    "cr2",
    "nef",
    "arw",
  ],
  video: ["mp4", "mov", "m4v", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "3gp"],
  audio: ["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "aiff", "aif", "wma"],
  document: [
    "pdf",
    "doc",
    "docx",
    "rtf",
    "odt",
    "pages",
    "xls",
    "xlsx",
    "ods",
    "numbers",
    "csv",
    "ppt",
    "pptx",
    "odp",
    "key",
    "epub",
  ],
  text: [
    "txt",
    "md",
    "markdown",
    "json",
    "yaml",
    "yml",
    "toml",
    "xml",
    "html",
    "css",
    "js",
    "jsx",
    "ts",
    "tsx",
    "rs",
    "go",
    "py",
    "rb",
    "java",
    "kt",
    "swift",
    "c",
    "h",
    "cpp",
    "hpp",
    "cs",
    "php",
    "sh",
    "sql",
    "log",
  ],
};

export function narrowOf(filters: FilesFilters, now = Date.now()): SearchNarrow | undefined {
  const narrow: SearchNarrow = {};
  if (filters.kind === "folder") narrow.folders = true;
  else if (filters.kind !== "any") narrow.extensions = EXTENSIONS[filters.kind] ?? [];
  if (filters.size === "small") narrow.sizeBelow = MB;
  if (filters.size === "medium") Object.assign(narrow, { sizeAtLeast: MB, sizeBelow: 100 * MB });
  if (filters.size === "large")
    Object.assign(narrow, { sizeAtLeast: 100 * MB, sizeBelow: 1024 * MB });
  if (filters.size === "huge") narrow.sizeAtLeast = 1024 * MB;
  if (filters.modified !== "any") {
    const start = new Date(now);
    start.setHours(0, 0, 0, 0);
    const days = filters.modified === "week" ? 7 : filters.modified === "month" ? 30 : 365;
    narrow.modifiedAfter = filters.modified === "today" ? start.getTime() : now - days * DAY;
  }
  return Object.keys(narrow).length ? narrow : undefined;
}

function tagsPass(item: FileItem, tags: string[] | undefined) {
  if (!tags?.length) return true;
  return tags.every((tag) => item.tags.some((other) => other.name === tag));
}

export function passes(item: FileItem, filters: FilesFilters, now: number) {
  return (
    tagsPass(item, filters.tags) &&
    kindPasses(item, filters.kind) &&
    sizePasses(item, filters.size) &&
    datePasses(item, filters.modified, now)
  );
}
