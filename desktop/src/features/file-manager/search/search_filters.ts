import { previewKind, type SearchNarrow } from "@/features/file-access";
import {
  changedAfter,
  datePasses,
  sizePasses,
  sizeRange,
  type DateFilter,
  type SizeFilter,
} from "@misty/work/files/size_and_date";
import { mimeFromName } from "@/features/file-manager/inspector/file_mime";
import { itemShape, type FileItem } from "@/features/file-manager/model";

export type KindFilter = "any" | "folder" | "document" | "picture" | "video" | "audio" | "text";
export type WhereFilter = "here" | "everywhere";

export {
  dateOptions,
  sizeOptions,
  type DateFilter,
  type SizeFilter,
} from "@misty/work/files/size_and_date";

export interface FilesFilters {
  kind: KindFilter;
  size: SizeFilter;
  modified: DateFilter;
  where: WhereFilter;
  tags?: string[];
}

export const noFilters: FilesFilters = {
  kind: "any",
  size: "any",
  modified: "any",
  where: "here",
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

export const whereOptions: { value: WhereFilter; label: string }[] = [
  { value: "here", label: "This folder" },
  { value: "everywhere", label: "Everywhere" },
];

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
  const [from, below] = sizeRange(filters.size);
  if (from !== undefined) narrow.sizeAtLeast = from;
  if (below !== undefined) narrow.sizeBelow = below;
  const after = changedAfter(filters.modified, now);
  if (after !== undefined) narrow.modifiedAfter = after;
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
    sizePasses({ size: item.size, folder: itemShape(item) === "folder" }, filters.size) &&
    datePasses(item.modifiedMs, filters.modified, now)
  );
}
