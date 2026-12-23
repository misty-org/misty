import { invoke } from "@/shared/platform/native_invoke";
import type {
  Conflict,
  FileEntry,
  FileHead,
  FileInfo,
  FolderSize,
  IndexStatus,
  Resolution,
  TransferResult,
  TrashedItem,
} from "./disk";

/** A folder another computer offers to start from. */
export interface ComputerPlace {
  name: string;
  path: string;
  kind: "home" | "desktop" | "documents" | "downloads" | "applications" | "drive";
}

export interface ComputerHello {
  name: string;
  platform: string;
  home: string;
  places: ComputerPlace[];
}

export interface ComputerListing {
  path: string;
  entries: FileEntry[];
  /** The folder holds more than one answer can carry. */
  truncated: boolean;
}

interface ComputerOps {
  "files.hello": { input: Record<string, never>; output: ComputerHello };
  "files.list": { input: { path: string; hidden: boolean }; output: ComputerListing };
  "files.info": { input: { path: string }; output: FileInfo };
  "files.read_head": { input: { path: string; limit: number }; output: FileHead };
  "files.folder_size": { input: { path: string }; output: FolderSize };
  "files.thumbnail": {
    input: { path: string; size: number };
    output: { mime: string; data: string } | null;
  };
  "files.find": {
    input: { query: string; path?: string; limit: number };
    output: { items: FileEntry[]; state: IndexStatus["state"] };
  };
  "files.create_folder": { input: { dir: string; name: string }; output: FileEntry };
  "files.rename": { input: { path: string; name: string }; output: FileEntry };
  /** What was done and what wasn't are both told, since one item that fails doesn't stop the rest. */
  "files.duplicate": {
    input: { paths: string[] };
    output: { created: string[]; failed: TransferResult["failed"] };
  };
  "files.trash": {
    input: { paths: string[] };
    output: { trashed: TrashedItem[]; failed: TransferResult["failed"] };
  };
}

const on = <K extends keyof ComputerOps>(
  device: string,
  name: K,
  input: ComputerOps[K]["input"],
): Promise<ComputerOps[K]["output"]> => invoke("files_op_on", { device, name, input });

/** Null is this computer. */
export interface Route {
  from: string | null;
  to: string | null;
}

/** Files on the person's other computers. Each request goes to the one computer it names. */
export const computerFiles = {
  hello: (device: string) => on(device, "files.hello", {}),
  list: (device: string, path: string, hidden: boolean) =>
    on(device, "files.list", { path, hidden }),
  info: (device: string, path: string) => on(device, "files.info", { path }),
  readHead: (device: string, path: string, limit: number) =>
    on(device, "files.read_head", { path, limit }),
  folderSize: (device: string, path: string) => on(device, "files.folder_size", { path }),
  thumbnail: (device: string, path: string, size: number) =>
    on(device, "files.thumbnail", { path, size }),
  find: (device: string, query: string, path: string | undefined, limit: number) =>
    on(device, "files.find", { query, ...(path ? { path } : {}), limit }),
  createFolder: (device: string, dir: string, name: string) =>
    on(device, "files.create_folder", { dir, name }),
  rename: (device: string, path: string, name: string) =>
    on(device, "files.rename", { path, name }),
  duplicate: (device: string, paths: string[]) => on(device, "files.duplicate", { paths }),
  trash: (device: string, paths: string[]) => on(device, "files.trash", { paths }),

  conflicts: (route: Route, sources: string[], dir: string) =>
    invoke<Conflict[]>("files_conflicts_on", { ...route, sources, dir }),
  transfer: (
    op: "copy" | "move",
    route: Route,
    sources: string[],
    dir: string,
    resolutions: Record<string, Resolution>,
    opId: string,
  ) =>
    invoke<TransferResult>("files_transfer_on", { op, ...route, sources, dir, resolutions, opId }),

  /** Copies one file here to look at. `fetchDone` removes it again. */
  fetch: (device: string, path: string, opId: string) =>
    invoke<{ path: string }>("files_fetch", { device, path, opId }),
  fetchDone: (path: string) => invoke<void>("files_fetch_done", { path }),
};

/** The code another computer, or the way to it, gave with an error. */
export function refusalCode(cause: unknown): string | undefined {
  if (!cause || typeof cause !== "object" || !("code" in cause)) return undefined;
  return typeof cause.code === "string" && cause.code ? cause.code : undefined;
}
