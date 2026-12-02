import { invoke } from "@/shared/platform/native_invoke";
import type { FileEntry, FinderTag } from "./disk";

export type SourceKind = "folder" | "volume" | "network" | "bucket" | "cloud_drive" | "computer";
export type Availability = "live" | "degraded" | "lost";

export type SourceOrigin =
  | { type: "local"; path: string; volume?: string }
  | {
      type: "cloud";
      service: string;
      account: string;
      root: string;
      options: Record<string, string>;
    }
  | { type: "computer"; device: string; device_name: string; source: string; root: string };

export interface Source {
  id: string;
  kind: SourceKind;
  name: string;
  origin: SourceOrigin;
  contents: boolean;
  versions?: boolean;
  peerWrites?: boolean;
  shared: boolean;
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

export interface Peer {
  device: string;
  name: string;
  endpoint: string;
  online: boolean;
}

export interface SourcePlaces {
  sources: Source[];
  volumes: Volume[];
  computers: Peer[];
}

export interface SourceStat {
  path: string;
  name: string;
  folder: boolean;
  size: number;
  modified: number;
  etag?: string;
  tags?: FinderTag[];
}

export interface TaggedSourceItem extends SourceStat {
  source: string;
  writable: boolean;
}

export interface SharedSource {
  id: string;
  name: string;
  kind: string;
  records: number;
}

export interface Computer {
  device: string;
  name: string;
  online: boolean;
  sources: SharedSource[];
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
  atMs?: number;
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
  | { direction: "upload"; source: string; folder: string; paths: string[] }
  | { direction: "send"; device: string; computer: string; paths: string[] };

export const sourcesEvent = "sources://changed";

export const sourcesAPI = {
  places: () => invoke<SourcePlaces>("sources_places"),
  addFolder: (path: string, contents: boolean) =>
    invoke<Source>("sources_add_folder", { path, contents }),
  addCloud: (request: CloudRequest) => invoke<Source>("sources_add_cloud", { request }),
  cloudSignIn: (request: { service: string; name: string; root?: string; contents?: boolean }) =>
    invoke<string>("sources_cloud_sign_in", { request }),
  cloudOffered: () => invoke<string[]>("sources_cloud_offered"),
  sftpServerKey: (endpoint: string) =>
    invoke<SftpServerKey>("sources_sftp_server_key", { endpoint }),
  sftpTrust: (host: string, port: number, key: string) =>
    invoke<void>("sources_sftp_trust", { host, port, key }),
  remove: (id: string) => invoke<void>("sources_remove", { id }),
  rescan: (id: string) => invoke<void>("sources_rescan", { id }),
  set: (
    id: string,
    change: {
      contents?: boolean;
      shared?: boolean;
      name?: string;
      versions?: boolean;
      peerWrites?: boolean;
    },
  ) =>
    invoke<Source>("sources_set", {
      id,
      contents: change.contents ?? null,
      shared: change.shared ?? null,
      name: change.name ?? null,
      versions: change.versions ?? null,
      peerWrites: change.peerWrites ?? null,
    }),
  listDir: (id: string, path: string) => invoke<SourceStat[]>("sources_list_dir", { id, path }),
  read: (id: string, path: string, offset: number, length: number) =>
    invoke<ArrayBuffer>("sources_read", { id, path, offset, length }),
  openCopy: (id: string, path: string) => invoke<string>("sources_open_copy", { id, path }),
  create: (id: string, folder: string, name: string, kind: "folder" | "file") =>
    invoke<SourceStat>("sources_create", { id, folder, name, kind }),
  rename: (id: string, path: string, name: string) =>
    invoke<string>("sources_rename", { id, path, name }),
  transfer: (direction: SourceTransfer, opId: string) =>
    invoke<{ created: string[]; failed: { path: string; error: string }[]; cancelled: boolean }>(
      "sources_transfer",
      { direction, opId },
    ),
  media: (id: string, path: string) => invoke<Media | null>("sources_media", { id, path }),
  byDate: (id: string) => invoke<SourceStat[]>("sources_by_date", { id }),
  transcribe: (id: string, path: string) => invoke<void>("sources_transcribe", { id, path }),
  transcript: (id: string, path: string) =>
    invoke<{ start: number; end: number; text: string }[] | null>("sources_transcript", {
      id,
      path,
    }),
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
  ) => invoke<{ path: string; error: string }[]>("sources_trash_duplicates", { keep, remove }),
  copies: (id?: string) => invoke<Redundancy>("sources_copies", { id: id ?? null }),
  duplicates: () => invoke<DuplicateSet[]>("sources_duplicates"),
  copiesOf: (path: string, id?: string) =>
    invoke<SourceCopy[]>("sources_copies_of", { id: id ?? null, path }),
  sizeTree: (id: string, path: string) =>
    invoke<{ name: string; path: string; folder: boolean; bytes: number; items: number }[]>(
      "sources_size_tree",
      { id, path },
    ),
  trash: (id: string, paths: string[]) =>
    invoke<{ path: string; error: string }[]>("sources_trash", { id, paths }),
  transcribed: (paths: string[]) => invoke<string[]>("sources_transcribed", { paths }),
  pictureLabels: (path: string, source?: string) =>
    invoke<string[]>("sources_picture_labels", { path, source: source ?? null }),
  meaning: (query: string, source: string | null, limit = 30) =>
    invoke<ContentHit[]>("sources_meaning_search", { query, source, limit }),
  search: (query: string, where: { folder?: string; source?: string; path?: string }, limit = 50) =>
    invoke<ContentHit[]>("sources_search", {
      query,
      folder: where.folder ?? null,
      source: where.source ?? null,
      path: where.path ?? null,
      limit,
    }),
  computers: () => invoke<Computer[]>("computers_list"),
  addComputerSource: (device: string, source: string, name: string) =>
    invoke<Source>("computers_add_source", { device, source, name }),
  sendToComputer: (path: string, device: string, source: string, folder: string) =>
    invoke<string>("files_send_to_computer", { path, device, source, folder }),
};
