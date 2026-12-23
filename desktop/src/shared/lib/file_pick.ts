import { invoke } from "@/shared/platform/native_invoke";

export interface FilePickOptions {
  title?: string;
  accept?: string | readonly string[];
  multiple?: boolean;
}

export interface PathPickOptions extends FilePickOptions {
  folders?: boolean;
  start?: string;
}

export function acceptList(accept: FilePickOptions["accept"]): string[] {
  if (!accept) return [];
  const kinds = typeof accept === "string" ? accept.split(",") : accept;
  return kinds.map((kind) => kind.trim().toLowerCase()).filter(Boolean);
}

const MIME: Record<string, string> = {
  apng: "image/apng",
  avif: "image/avif",
  bmp: "image/bmp",
  csv: "text/csv",
  gif: "image/gif",
  heic: "image/heic",
  htm: "text/html",
  html: "text/html",
  jpeg: "image/jpeg",
  jpg: "image/jpeg",
  json: "application/json",
  m4a: "audio/mp4",
  md: "text/markdown",
  mov: "video/quicktime",
  mp3: "audio/mpeg",
  mp4: "video/mp4",
  pdf: "application/pdf",
  png: "image/png",
  svg: "image/svg+xml",
  txt: "text/plain",
  wav: "audio/wav",
  webm: "video/webm",
  webp: "image/webp",
  zip: "application/zip",
};

function nameOf(path: string): string {
  const parts = path.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts[parts.length - 1] ?? "file";
}

function mimeOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return (dot >= 0 && MIME[name.slice(dot + 1).toLowerCase()]) || "";
}

async function readPicked(path: string): Promise<File> {
  const bytes = await invoke<ArrayBuffer | number[]>("files_pick_read", { path });
  const buffer = bytes instanceof ArrayBuffer ? bytes : new Uint8Array(bytes).buffer;
  const name = nameOf(path);
  return new File([buffer], name, { type: mimeOf(name), lastModified: Date.now() });
}

export function pickPaths(options: PathPickOptions = {}): Promise<string[]> {
  return invoke<string[]>("files_pick", {
    title: options.title,
    folders: options.folders ?? false,
    multiple: options.multiple ?? false,
    accept: acceptList(options.accept),
    start: options.start,
  });
}

export async function pickFiles(options: FilePickOptions = {}): Promise<File[]> {
  const paths = await pickPaths({ ...options, folders: false });
  return Promise.all(paths.map(readPicked));
}

export async function pickFile(options: Omit<FilePickOptions, "multiple"> = {}) {
  const [file] = await pickFiles({ ...options, multiple: false });
  return file;
}
