import type { FileMarkKind } from "@misty/ui-native";
import { datePasses, sizePasses, type DateFilter, type SizeFilter } from "@misty/work/files/size_and_date";
import { filterOf, filters, kindName, kindOf, shownWith, sizeText, type LibraryFilter, type Shown } from "@/library/kinds";
import type { FilePlace, PhoneFile } from "./source";

const extensionOf = (name: string) => /.\.([^.]+)$/.exec(name)?.[1]?.toLowerCase() ?? "";

/** Kinds of text that a computer's folders hold and a Library rarely does. */
const texts = new Set(
  "ts tsx js jsx mjs cjs py rb go rs swift kt java c h cc cpp hpp cs php sh zsh bash fish sql css scss less svg toml ini conf cfg env properties gradle lock diff patch tex srt vtt jsonl ndjson plist gitignore dockerfile makefile license readme".split(" "),
);
const pictures = new Set("png jpg jpeg gif webp heic heif tif tiff bmp svg mp4 m4v mov webm mkv avi pdf docx xlsx pptx key pages numbers psd".split(" "));

/** What a file's contents are shown with. Files also opens code and settings as text. */
export function shownAs(name: string): Shown {
  const shown = shownWith(name);
  if (shown !== "none") return shown;
  return texts.has(extensionOf(name) || name.toLowerCase().replace(/^\./, "")) ? "text" : "none";
}

/** Whether a small picture of it is worth asking for. */
export const pictured = (file: PhoneFile) => !file.folder && pictures.has(extensionOf(file.name));

export const markOf = (file: PhoneFile): FileMarkKind => (file.folder ? "folder" : kindOf(file.name));

export function kindWord(file: PhoneFile) {
  if (file.folder) return "Folder";
  const kind = kindName(file.name);
  const extension = extensionOf(file.name);
  return kind === "File" && extension ? `${extension.toUpperCase()} file` : kind;
}

/** The kinds a folder can be narrowed to: the Library's, and folders. */
export type KindFilter = "folder" | LibraryFilter;
export const kindFilters: readonly { value: KindFilter; label: string }[] = [{ value: "folder", label: "Folders" }, ...filters];

/** What a folder is narrowed to. A file has to pass each of them. */
export type Narrowed = { kinds: readonly KindFilter[]; size: SizeFilter; date: DateFilter; /** One of these is enough. */ tags: readonly string[] };
export const everything: Narrowed = { kinds: [], size: "any", date: "any", tags: [] };
export const narrows = ({ kinds, size, date, tags }: Narrowed) => kinds.length > 0 || size !== "any" || date !== "any" || tags.length > 0;

export const passes = (file: PhoneFile, { kinds, size, date, tags }: Narrowed, labels: readonly { name: string }[], now: number) =>
  (!kinds.length || kinds.includes(file.folder ? "folder" : filterOf(file.name))) &&
  sizePasses(file, size) &&
  datePasses(file.modifiedAt, date, now) &&
  (!tags.length || labels.some(({ name }) => tags.includes(name)));

export function bytesText(bytes: number) {
  if (bytes < 1_000_000_000) return sizeText(bytes);
  return bytes < 1e12 ? `${(bytes / 1e9).toFixed(1)} GB` : `${(bytes / 1e12).toFixed(1)} TB`;
}

export const partText = (done: number, total: number) => `${Math.floor((100 * done) / total)}%`;

/** How much of a file is here, or what share of it when its size isn't known, as with a photo. */
export function farText(file: PhoneFile, { done, total }: { done: number; total: number }) {
  if (!total) return undefined;
  return file.size ? `${bytesText((file.size * done) / total)} of ${bytesText(file.size)}` : partText(done, total);
}

export const countText = (count: number, one = "item") => `${count.toLocaleString()} ${one}${count === 1 ? "" : "s"}`;

/** “Plan.docx”, or "3 items". */
export const titleFor = (files: readonly Pick<PhoneFile, "name">[]) => (files.length === 1 ? `“${files[0]!.name}”` : countText(files.length));

export const dateText = (at: number) =>
  at > 0 ? new Date(at).toLocaleString(undefined, { year: "numeric", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }) : "Not known";

/** Says what is wrong with a name, or nothing. */
export function nameProblem(name: string) {
  if (!name.trim()) return "Give it a name.";
  if (name === "." || name === "..") return `“${name}” can't be used as a name.`;
  return /[\\/\0]/.test(name) ? "A name can't have a slash in it." : undefined;
}

// iOS and other systems write é in two ways, so both are brought to one.
export const plainName = (name: string) => name.normalize("NFC").toLowerCase();

/** Says whether a name has every one of the words. */
export function namesWith(words: string) {
  const wanted = plainName(words).split(/\s+/).filter(Boolean);
  return (name: string) => {
    const plain = plainName(name);
    return wanted.every((word) => plain.includes(word));
  };
}

/** "Notes 2.md" while "Notes.md" is taken. */
export function freeName(name: string, taken: ReadonlySet<string>, folder: boolean) {
  const used = new Set([...taken].map((item) => item.toLowerCase()));
  const [, stem = name, extension = ""] = (folder ? undefined : /^(.+?)(\.[^.]+)?$/.exec(name)) ?? [];
  let free = name;
  for (let count = 2; used.has(free.toLowerCase()); count++) free = `${stem} ${count}${extension}`;
  return free;
}

/** One folder on the way to a page: its path, and what it is called. */
export type Step = { path: string; name: string };

/** The folder that holds a path. Windows computers write theirs with backslashes. */
export function folderAbove(path: string) {
  const separator = path.includes("\\") && !path.includes("/") ? "\\" : "/";
  const at = path.replace(/[\\/]+$/, "").lastIndexOf(separator);
  if (at <= 0) return separator;
  const above = path.slice(0, at);
  return /^[A-Za-z]:$/.test(above) ? `${above}${separator}` : above;
}

/** The folder a file is in. A picture's path is only its id, so its page has to know. */
export const folderOf = (place: FilePlace, file: PhoneFile, trail: readonly Step[]) =>
  place.kind === "photos" ? (trail.at(-1)?.path ?? place.root) : folderAbove(file.path);

/** A short name for a file or a place, safe as the name of a file on this phone. */
export function keyOf(text: string) {
  let a = 0x811c9dc5;
  let b = 0x01000193;
  for (let index = 0; index < text.length; index++) {
    a = Math.imul(a ^ text.charCodeAt(index), 16777619);
    b = Math.imul(b + text.charCodeAt(index), 2246822519) ^ (b >>> 13);
  }
  return (a >>> 0).toString(36) + (b >>> 0).toString(36);
}

const order = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export type FilesSort = "name" | "changed" | "size";

/** Folders first, as on the computer. Photos lists its albums in an order of its own. */
export function sorted(files: readonly PhoneFile[], sort: FilesSort, albums = false) {
  const byName = (a: PhoneFile, b: PhoneFile) => order.compare(a.name, b.name);
  return [...files].sort((a, b) => {
    if (a.folder !== b.folder) return a.folder ? -1 : 1;
    if (a.folder && albums) return 0;
    if (sort === "changed") return b.modifiedAt - a.modifiedAt || byName(a, b);
    if (sort === "size") return b.size - a.size || byName(a, b);
    return byName(a, b);
  });
}
