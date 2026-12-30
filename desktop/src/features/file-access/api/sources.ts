import { invoke } from "@/shared/platform/native_invoke";
import type { Deleted, Failure, FileEntry, FinderTag } from "./disk";

export type SourceKind = "folder" | "volume" | "network" | "bucket" | "cloud_drive";
export type Availability = "live" | "degraded" | "lost";

export type SourceOrigin =
  | { type: "local"; path: string; volume?: string }
  | {
      type: "cloud";
      service: string;
      account: string;
      root: string;
      options: Record<string, string>;
    };

export interface Source {
  id: string;
  kind: SourceKind;
  name: string;
  origin: SourceOrigin;
  contents: boolean;
  versions?: boolean;
  availability: Availability;
  createdAt: number;
  indexedAt: number | null;
  records: number;
  bytes: number;
}

export interface Volume {
  fingerprint: string;
  name: string;
  mount: string;
  from: string;
  fsType: string;
  kind: "primary" | "external" | "network" | "virtual";
  total: number;
  free: number;
  readOnly: boolean;
}

export interface SourcePlaces {
  sources: Source[];
  volumes: Volume[];
}

export interface SourceStat {
  path: string;
  name: string;
  folder: boolean;
  size: number;
  modified: number;
  etag?: string;
  /** The storage shows it but has no file to give, such as a Google Doc. */
  onlineOnly?: boolean;
  tags?: FinderTag[];
}

export interface TaggedSourceItem extends SourceStat {
  source: string;
  writable: boolean;
}

export interface SftpServerKey {
  host: string;
  port: number;
  algorithm: string;
  fingerprint: string;
  key: string;
  standing: "known" | "unknown" | "changed";
}

export interface CloudRequest {
  service: string;
  name: string;
  root?: string;
  options?: Record<string, string>;
  secrets?: Record<string, string>;
  contents?: boolean;
}

export type ContentHit = {
  item:
    | { kind: "disk"; entry: FileEntry }
    | { kind: "source"; source: string; writable: boolean; stat: SourceStat };
  snippet: string;
  score: number;
};

export interface SourceCopy {
  source: string;
  sourceName: string;
  path: string;
  size: number;
}

export interface PlaceCopies {
  source: string;
  name: string;
  files: number;
  checked: number;
  elsewhere: number;
  alone: number;
  aloneBytes: number;
}

export interface Redundancy {
  places: PlaceCopies[];
  onlyHere: SourceCopy[];
}

export interface DuplicateSet {
  contentId: string;
  size: number;
  copies: SourceCopy[];
}

export interface Media {
  kind: "picture" | "video" | "audio";
  width?: number;
  height?: number;
  takenAt?: number;
  camera?: string;
  durationMs?: number;
  format?: string;
  lens?: string;
  iso?: number;
  aperture?: number;
  exposure?: string;
  focalLength?: number;
  latitude?: number;
  longitude?: number;
  orientation?: number;
  codec?: string;
  bitrateKbps?: number;
  sampleRate?: number;
  channels?: number;
  artist?: string;
  album?: string;
  title?: string;
  genre?: string;
  year?: number;
}

export interface SyncRule {
  id: string;
  fromSource: string;
  fromPath: string;
  toSource: string;
  toPath: string;
  createdAt: number;
  lastRun: number | null;
  lastCopied: number;
  lastError: string | null;
}

export type SourceTransfer =
  | { direction: "download"; source: string; paths: string[]; dir: string }
  | { direction: "upload"; source: string; folder: string; paths: string[] };

export const sourcesEvent = "sources://changed";
export const signInFailedEvent = "sources://sign-in-failed";

export interface SignInFailed {
  service: string;
  error: string;
}

const DECLINED = "Nothing was deleted.";

/** `cancelled` when the person said no in the system's own question, so all of it is still there. */
const trashed = (work: Promise<Failure[]>): Promise<Deleted> =>
  work.then(
    (failed) => ({ failed, cancelled: false }),
    (cause: unknown) => {
      if ((cause instanceof Error ? cause.message : cause) !== DECLINED) throw cause;
      return { failed: [], cancelled: true };
    },
  );

/** An item someone picked. A bucket can show a file and a folder of one path. */
export type PickedItem = { path: string; folder: boolean };

export const sourcesAPI = {
  places: () => invoke<SourcePlaces>("sources_places"),
  addFolder: (path: string, contents: boolean) =>
    invoke<Source>("sources_add_folder", { path, contents }),
  addCloud: (request: CloudRequest) => invoke<Source>("sources_add_cloud", { request }),
  cloudSignIn: (request: { service: string; name: string; root?: string; contents?: boolean }) =>
    invoke<string>("sources_cloud_sign_in", { request }),
  sftpServerKey: (endpoint: string) =>
    invoke<SftpServerKey>("sources_sftp_server_key", { endpoint }),
  sftpTrust: (host: string, port: number, key: string) =>
    invoke<void>("sources_sftp_trust", { host, port, key }),
  remove: (id: string) => invoke<void>("sources_remove", { id }),
  rescan: (id: string) => invoke<void>("sources_rescan", { id }),
  set: (id: string, change: { contents?: boolean; name?: string; versions?: boolean }) =>
    invoke<Source>("sources_set", {
      id,
      contents: change.contents ?? null,
      name: change.name ?? null,
      versions: change.versions ?? null,
    }),
  listDir: (id: string, path: string) => invoke<SourceStat[]>("sources_list_dir", { id, path }),
  read: (id: string, path: string, offset: number, length: number) =>
    invoke<ArrayBuffer>("sources_read", { id, path, offset, length }),
  openCopy: (id: string, path: string) => invoke<string>("sources_open_copy", { id, path }),
  create: (id: string, folder: string, name: string, kind: "folder" | "file") =>
    invoke<SourceStat>("sources_create", { id, folder, name, kind }),
  rename: (id: string, item: PickedItem, name: string) =>
    invoke<string>("sources_rename", { id, path: item.path, name, folder: item.folder }),
  transfer: (direction: SourceTransfer, opId: string) =>
    invoke<{ created: string[]; failed: { path: string; error: string }[]; cancelled: boolean }>(
      "sources_transfer",
      { direction, opId },
    ),
  media: (id: string, path: string) => invoke<Media | null>("sources_media", { id, path }),
  byDate: (id: string) => invoke<SourceStat[]>("sources_by_date", { id }),
  setTags: (id: string, paths: string[], tags: FinderTag[]) =>
    invoke<void>("sources_set_tags", { id, paths, tags }),
  tagged: (name: string) => invoke<TaggedSourceItem[]>("sources_tagged", { name }),
  tagNames: () => invoke<FinderTag[]>("sources_tag_names"),
  syncRules: () => invoke<SyncRule[]>("sources_sync_rules"),
  syncAdd: (from: string, fromPath: string, to: string, toPath: string) =>
    invoke<SyncRule>("sources_sync_add", { from, fromPath, to, toPath }),
  syncRun: (id: string) => invoke<void>("sources_sync_run", { id }),
  syncRemove: (id: string) => invoke<void>("sources_sync_remove", { id }),
  trashDuplicates: (
    keep: { source: string; path: string },
    remove: { source: string; path: string }[],
  ) => trashed(invoke<Failure[]>("sources_trash_duplicates", { keep, remove })),
  copies: (id?: string) => invoke<Redundancy>("sources_copies", { id: id ?? null }),
  duplicates: () => invoke<DuplicateSet[]>("sources_duplicates"),
  copiesOf: (path: string, id?: string) =>
    invoke<SourceCopy[]>("sources_copies_of", { id: id ?? null, path }),
  sizeTree: (id: string, path: string) =>
    invoke<{ name: string; path: string; folder: boolean; bytes: number; items: number }[]>(
      "sources_size_tree",
      { id, path },
    ),
  trash: (id: string, items: PickedItem[]) =>
    trashed(invoke<Failure[]>("sources_trash", { id, items })),
  search: (query: string, where: { folder?: string; source?: string; path?: string }, limit = 50) =>
    invoke<ContentHit[]>("sources_search", {
      query,
      folder: where.folder ?? null,
      source: where.source ?? null,
      path: where.path ?? null,
      limit,
    }),
};
