import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke } from "@/shared/platform/native_invoke";
import type { FileOps } from "./ops";
import type {
  ArchiveLook,
  MergePolicy,
  OrganizeBy,
  Period,
  Plan,
  PutBackDoubt,
  RenameRule,
  TextFile,
} from "./ops";
import { hasTauriInternals, safeTauriAssetUrl } from "@/shared/platform/tauri";

export interface SearchNarrow {
  folders?: boolean;
  sizeAtLeast?: number;
  sizeBelow?: number;
  modifiedAfter?: number;
  extensions?: string[];
}

export interface BackupSettings {
  folder: string | null;
  daily: boolean;
  versions: boolean;
  lastAt: number | null;
}

export interface CloudClients {
  gdriveClientId: string;
  /** Whether a Google client secret is saved. The secret itself never comes back to a page. */
  gdriveSecretSaved: boolean;
  onedriveClientId: string;
  dropboxClientId: string;
}

/** What is left out stays as it was. An empty text removes that detail. */
export interface CloudClientsChange {
  gdriveClientId?: string;
  gdriveClientSecret?: string;
  onedriveClientId?: string;
  dropboxClientId?: string;
}

export type ExportFrom =
  { kind: "disk"; path: string } | { kind: "place"; source: string; path: string };

export interface FileVersion {
  id: number;
  size: number;
  atMs: number;
  who: "person" | "agent" | "files" | string;
}

export interface FinderTag {
  name: string;
  color: number;
}

export type FileKind = "folder" | "file" | "link" | "package";

export interface FileEntry {
  name: string;
  path: string;
  kind: FileKind;
  size: number;
  modifiedMs: number;
  createdMs: number;
  /** When it came to its folder. Only a Mac keeps that, and not for every item. */
  addedMs?: number;
  hidden: boolean;
  ext?: string;
  linkTarget?: string;
  /** Its bytes are only in the cloud, as with iCloud Drive, so reading it downloads it. */
  onlineOnly?: boolean;
  tags?: FinderTag[];
}

export interface Listing {
  path: string;
  entries: FileEntry[];
}

export interface FileInfo {
  entry: FileEntry;
  kindLabel: string;
  parent: string;
  permissions: string;
  owner?: string;
  ownedByYou: boolean;
  dimensions?: { width: number; height: number };
  defaultApp?: string;
}

export interface FolderSize {
  bytes: number;
  items: number;
}

export interface FreeSpace {
  free: number;
  total: number;
}

export interface Drive {
  name: string;
  path: string;
  removable: boolean;
}

export interface Places {
  home: string;
  desktop?: string;
  documents?: string;
  downloads?: string;
  applications?: string;
  drives: Drive[];
}

export interface Conflict {
  source: string;
  existing: FileEntry;
}

export type Resolution = "replace" | "keep-both" | "skip";

export interface Failure {
  path: string;
  error: string;
  /** Tells an error another computer has a code for from the others. */
  code?: string;
}

export interface TransferResult {
  created: string[];
  failed: Failure[];
  cancelled: boolean;
}

export type JobStatus = "queued" | "running" | "paused" | "completed" | "failed" | "cancelled";

export interface Progress {
  opId: string;
  jobId?: string;
  label: string;
  status?: JobStatus;
  /** False for a copy to or from another device, which can only be stopped. */
  canPause?: boolean;
  doneBytes: number;
  totalBytes: number;
  item?: string;
  error?: string;
}

export interface JobRow {
  id: string;
  kind: string;
  label: string;
  status: JobStatus;
  priority: "low" | "normal" | "high";
  progress: { done: number; total: number; unit: "items" | "bytes"; item?: string } | null;
  /** What a finished job answered with, by its kind. */
  output?: unknown;
  error: string | null;
  createdAt: number;
  updatedAt: number;
  finishedAt: number | null;
}

export interface TrashedItem {
  id: string;
  name: string;
  originalPath: string;
  trashedPath: string;
  trashedAt: number;
  kind: FileKind;
  size: number;
}

export interface UndoState {
  undo?: string;
  redo?: string;
}

export interface ClipboardFiles {
  paths: string[];
  cut: boolean;
  /** Changes whenever something is copied, where the system says so. */
  stamp?: number;
}

export interface AppChoice {
  name: string;
  path: string;
  isDefault: boolean;
}

export interface RenamePreview {
  from: string;
  to: string;
  clash: boolean;
  /** What is wrong with the new name, when it clashes. */
  problem?: string;
}

export interface DuplicateGroup {
  size: number;
  hash: string;
  paths: string[];
}

export type CompareState = "same" | "changed" | "only-left" | "only-right";

export interface CompareRow {
  relative: string;
  state: CompareState;
  folder: boolean;
  leftSize?: number;
  rightSize?: number;
}

export interface IndexStatus {
  state: "off" | "indexing" | "ready";
  files: number;
}

/** What the person answered here when another of their devices asked for this computer's files. */
export interface DeviceAnswer {
  device: string;
  name: string;
  allowed: boolean;
  at: number;
}

export interface FolderGrant {
  id: string;
  agentId: string;
  root: string;
  caps: "read" | "read_write";
  label: string;
  createdAt: number;
  revokedAt: number | null;
}

/** What an agent may do in a folder: `ask` reads and asks before it changes something. */
export type FolderAllowed = "change" | "ask" | "read" | "never_change" | "nothing";

export interface FolderAccess {
  agentId: string;
  path: string;
  allowed: FolderAllowed;
  /** Another of the owner's computers, when the folder is there. */
  computer: string | null;
  computerName: string | null;
}

export type FolderAnswer = "allow" | "once" | "deny";

export interface FolderQuestion {
  id: string;
  agentId: string;
  place: string;
  path: string;
  change: boolean;
  computer: string | null;
  once: boolean;
}

export interface AgentChange {
  id: number;
  at: number;
  agentId: string;
  chatId: string;
  op: string;
  path: string;
  result: string;
  contentHash: string | null;
  replaced: string | null;
  bytes: number | null;
}

export const fileOp = <K extends keyof FileOps>(
  name: K,
  input: FileOps[K]["input"],
  opId?: string,
) => invoke<FileOps[K]["output"]>("files_op", { name, input, opId: opId ?? null });

/** `cancelled` says it stopped part way, with some of it already gone. */
export type Deleted = Pick<TransferResult, "failed" | "cancelled">;

/** `system` is allowed by the person, on a Mac where Misty doesn't have Full Disk Access. */
export type DiskAccess = "off" | "on" | "system";

export const closedBySystem = "macOS keeps this folder closed to Misty.";

export const disk = {
  granted: () => invoke<DiskAccess>("files_grant_status"),
  grant: () => invoke<DiskAccess>("files_grant"),
  openFullDiskSettings: () => invoke<void>("files_full_disk_settings"),
  revokeGrant: () => invoke<void>("files_grant_revoke"),
  devices: () => invoke<DeviceAnswer[]>("files_devices"),
  /** Misty asks in the system's own dialog, and this is the answer given there. */
  allowDevice: (device: string) => invoke<boolean>("files_device_allow", { device }),
  refuseDevice: (device: string) => invoke<void>("files_device_refuse", { device }),
  forgetDevice: (device: string) => invoke<void>("files_device_forget", { device }),

  places: () => invoke<Places>("files_places"),
  list: (path: string, hidden: boolean): Promise<Listing> =>
    fileOp("files.list", { path, hidden }) as Promise<Listing>,
  info: (path: string): Promise<FileInfo> => fileOp("files.info", { path }) as Promise<FileInfo>,
  folderSize: (path: string, opId: string) =>
    fileOp("files.folder_size", { path }, opId) as Promise<FolderSize>,
  freeSpace: (path: string) => fileOp("files.free_space", { path }) as Promise<FreeSpace>,
  watchOpen: (path: string, hidden: boolean) =>
    invoke<FolderWatch>("files_watch_open", { path, hidden }),
  watchClose: (id: string) => invoke<void>("files_watch_close", { id }),
  readHead: (path: string, limit: number): Promise<FileHead> =>
    fileOp("files.read_head", { path, limit }),
  readBytes: (path: string) => invoke<ArrayBuffer>("files_read_bytes", { path }),

  createFolder: (dir: string, name: string) =>
    fileOp("files.create_folder", { dir, name }) as Promise<FileEntry>,
  createFile: (dir: string, name: string) =>
    fileOp("files.create_file", { dir, name }) as Promise<FileEntry>,
  rename: (path: string, name: string) =>
    fileOp("files.rename", { path, name }) as Promise<FileEntry>,
  duplicate: (paths: string[]) => fileOp("files.duplicate", { paths }),
  conflicts: (sources: string[], dir: string) =>
    fileOp("files.conflicts", { sources, dir }) as Promise<Conflict[]>,
  transfer: (
    op: "copy" | "move",
    sources: string[],
    dir: string,
    resolutions: Record<string, Resolution>,
    opId: string,
  ) => invoke<TransferResult>("files_transfer", { op, sources, dir, resolutions, opId }),
  cancel: (opId: string) => invoke<void>("files_cancel", { opId }),
  jobs: () => invoke<JobRow[]>("jobs_list"),
  pauseJob: (id: string) => invoke<void>("jobs_pause", { id }),
  resumeJob: (id: string) => invoke<void>("jobs_resume", { id }),
  cancelJob: (id: string) => invoke<void>("jobs_cancel", { id }),
  clearFinishedJobs: () => invoke<void>("jobs_clear_finished"),
  giveFolder: (request: { agentId: string; path: string; writes?: boolean; label?: string }) =>
    invoke<FolderGrant>("agent_file_grant_create", { request }),
  folderGrants: (agentId?: string) =>
    invoke<FolderGrant[]>("agent_file_grants_list", { agentId: agentId ?? null }),
  removeFolderGrant: (id: string) => invoke<void>("agent_file_grant_revoke", { id }),
  folderAccess: () => invoke<FolderAccess[]>("agent_folder_access_list", { agentId: null }),
  setFolderAccess: ({ agentId, path }: FolderAccess, allowed: FolderAllowed) =>
    invoke<void>("agent_folder_access_set", { agentId, path, allowed }),
  removeFolderAccess: ({ agentId, path, computer }: FolderAccess) =>
    invoke<void>("agent_folder_access_remove", { agentId, path, computer }),
  folderQuestion: () => invoke<FolderQuestion | null>("agent_folder_question"),
  answerFolderQuestion: (id: string, said: FolderAnswer) =>
    invoke<void>("agent_folder_answer", { id, said }),
  agentChanges: (path: string) => invoke<AgentChange[]>("files_agent_changes", { path }),
  undoAgentChange: (path: string, replaced: string) =>
    invoke<string[]>("files_agent_change_undo", { path, replaced }),

  trash: (paths: string[]) => fileOp("files.trash", { paths }) as Promise<TrashedItem[]>,
  trashed: () => fileOp("files.trashed", {}) as Promise<TrashedItem[]>,
  putBackDoubts: (ids: string[]): Promise<PutBackDoubt[]> =>
    fileOp("files.put_back_doubts", { ids }),
  putBack: (ids: string[]) => fileOp("files.put_back", { ids }) as Promise<TransferResult>,
  deleteNow: (paths: string[], opId: string): Promise<Deleted> =>
    fileOp("files.delete_now", { paths }, opId),
  deleteTrashed: (ids: string[]) => fileOp("files.delete_trashed", { ids }) as Promise<Failure[]>,

  undoState: () => fileOp("files.undo_state", {}) as Promise<UndoState>,
  undo: () => fileOp("files.undo", {}) as Promise<UndoState>,
  redo: () => fileOp("files.redo", {}) as Promise<UndoState>,

  copyToClipboard: (paths: string[], cut: boolean) =>
    invoke<void>("files_clipboard_set", { paths, cut }),
  clipboard: () => invoke<ClipboardFiles>("files_clipboard"),
  /** Makes a file from copied text or a copied picture. */
  pasteNew: (dir: string) => fileOp("files.paste_new", { dir }),

  open: (paths: string[], confirmed = false) => invoke<void>("files_open", { paths, confirmed }),
  appsFor: (path: string) => invoke<AppChoice[]>("files_apps_for", { path }),
  openWith: (path: string, app: string, confirmed = false) =>
    invoke<void>("files_open_with", { path, app, confirmed }),
  reveal: (path: string) => invoke<void>("files_reveal", { path }),
  openTerminal: (path: string) => invoke<void>("files_open_terminal", { path }),

  starred: () => fileOp("files.starred", {}) as Promise<FileEntry[]>,
  star: (paths: string[], on: boolean) => fileOp("files.star", { paths, on }).then(() => undefined),
  recent: () => fileOp("files.recent", {}) as Promise<FileEntry[]>,
  noteRecent: (path: string) => fileOp("files.note_recent", { path }).then(() => undefined),
  tags: () => invoke<FinderTag[]>("files_tags"),
  setTags: (paths: string[], tags: FinderTag[]) =>
    fileOp("files.set_tags", { paths, tags }).then(() => undefined),
  tagged: (name: string) => fileOp("files.tagged", { name }) as Promise<FileEntry[]>,

  search: (query: string, scope: string | null, limit: number, narrow?: SearchNarrow) =>
    invoke<FileEntry[]>("files_search", { query, scope, limit, narrow: narrow ?? null }),
  indexStatus: () => invoke<IndexStatus>("files_index_status"),

  compress: (paths: string[], opId?: string) => fileOp("files.compress", { paths }, opId),
  extract: (path: string, opId: string) => fileOp("files.extract", { path }, opId),
  extractSome: (path: string, items: string[], opId: string) =>
    fileOp("files.extract_some", { path, items }, opId),
  lookInside: (path: string, opId: string): Promise<ArchiveLook> =>
    fileOp("files.look_inside", { path }, opId),
  headInside: (path: string, item: string, limit: number): Promise<FileHead> =>
    fileOp("files.head_inside", { path, item, limit }),
  readText: (path: string): Promise<TextFile> => fileOp("files.read_text", { path }),
  saveText: (path: string, text: string, stamp: string): Promise<TextFile> =>
    fileOp("files.save_text", { path, text, stamp }),
  /** A new file in a folder. Its lines end as they do in `like`. */
  saveTextAs: (dir: string, name: string, text: string, like: string) =>
    fileOp("files.save_text_as", { dir, name, text, like }) as Promise<FileEntry>,
  checksum: (path: string) => fileOp("files.checksum", { path }),
  media: (path: string) => fileOp("files.media", { path }),
  speedTest: (path: string, opId: string) => fileOp("files.speed_test", { path }, opId),
  eject: (path: string) => invoke<void>("files_eject", { path }),
  share: (paths: string[], x: number, y: number) => invoke<void>("files_share", { paths, x, y }),
  dragOut: (paths: string[]) => invoke<void>("files_drag_out", { paths }),
  versions: (path: string) => invoke<FileVersion[]>("files_versions", { path }),
  restoreVersion: (path: string, id: number) => invoke<void>("files_version_restore", { path, id }),
  versionCopy: (path: string, id: number) => invoke<string>("files_version_copy", { path, id }),
  backupSettings: () => invoke<BackupSettings>("files_backup_settings"),
  setBackupSettings: (settings: BackupSettings) =>
    invoke<BackupSettings>("files_set_backup_settings", { settings }),
  cloudClients: () => invoke<CloudClients>("files_cloud_clients"),
  setCloudClients: (clients: CloudClientsChange) =>
    invoke<CloudClients>("files_set_cloud_clients", { clients }),
  backUpNow: () => invoke<string>("files_back_up_now"),
  restoreBackup: (path: string) => invoke<void>("files_restore_backup", { path }),
  exportArchive: (from: ExportFrom, to: string, opId: string) =>
    invoke<{ created: string[]; failed: { path: string; error: string }[]; cancelled: boolean }>(
      "files_export",
      { from, to, opId },
    ),
  setVersionsLimit: (bytes: number | null) => invoke<void>("files_set_versions_limit", { bytes }),
  changeTag: (name: string, to: FinderTag | null) => invoke<void>("files_tag_change", { name, to }),
  collection: (kind: "screenshots" | "videos") => fileOp("files.collection", { kind }),
  sizeTree: (path: string, opId: string) => fileOp("files.size_tree", { path }, opId),
  organizePlan: (dir: string, by: OrganizeBy, period: Period) =>
    fileOp("files.organize_plan", { dir, by, period }),
  flattenPlan: (dir: string) => fileOp("files.flatten_plan", { dir }),
  mergePlan: (from: string, into: string, policy: MergePolicy) =>
    fileOp("files.merge_plan", { from, into, policy }),
  arrange: (plan: Plan, title: string, dir: string, opId: string) =>
    invoke<TransferResult>("files_arrange", { plan, title, dir, opId }),
  setAttributes: (path: string, change: { mode?: number; modifiedMs?: number; hidden?: boolean }) =>
    fileOp("files.set_attributes", { path, ...change }) as Promise<FileEntry>,

  makeLink: (path: string) => fileOp("files.make_link", { path }),
  renamePreview: (paths: string[], rule: RenameRule) =>
    fileOp("files.rename_preview", { paths, rule }) as Promise<RenamePreview[]>,
  renameMany: (paths: string[], rule: RenameRule) =>
    fileOp("files.rename_many", { paths, rule }) as Promise<TransferResult>,
  duplicates: (dir: string, opId: string) =>
    fileOp("files.duplicates", { dir }, opId) as Promise<DuplicateGroup[]>,
  compare: (left: string, right: string, opId: string) =>
    fileOp("files.compare", { left, right }, opId) as Promise<CompareRow[]>,

  agentDeleteOn: () => invoke<boolean>("files_agent_delete_status"),
  allowAgentDelete: () => invoke<boolean>("files_agent_delete_allow"),
  stopAgentDelete: () => invoke<void>("files_agent_delete_stop"),
};

export function thumbnailUrl(path: string, modifiedMs: number, size: number): string {
  const query = new URLSearchParams({
    kind: "thumbnail",
    size: String(size),
    v: String(modifiedMs),
  });
  return `${safeTauriAssetUrl(path, "misty-disk")}?${query.toString()}`;
}

export function fileUrl(path: string, modifiedMs: number): string {
  const query = new URLSearchParams({ kind: "file", v: String(modifiedMs) });
  return `${safeTauriAssetUrl(path, "misty-disk")}?${query.toString()}`;
}

/** A file in an archive, read without unpacking the rest. */
export function insideUrl(archive: string, item: string, modifiedMs: number): string {
  const query = new URLSearchParams({ kind: "file", v: String(modifiedMs), inside: item });
  return `${safeTauriAssetUrl(archive, "misty-disk")}?${query.toString()}`;
}

export function frameUrl(path: string, index: number, modifiedMs: number, size: number): string {
  const query = new URLSearchParams({
    kind: "frame",
    n: String(index),
    size: String(size),
    v: String(modifiedMs),
  });
  return `${safeTauriAssetUrl(path, "misty-disk")}?${query.toString()}`;
}

export function sourceThumbnailUrl(
  source: string,
  path: string,
  version: string,
  size: number,
): string {
  const query = new URLSearchParams({ kind: "thumbnail", size: String(size), v: version, source });
  return `${safeTauriAssetUrl(`/${path}`, "misty-disk")}?${query.toString()}`;
}

export function sourceFileUrl(source: string, path: string, version: string): string {
  const query = new URLSearchParams({ kind: "file", v: version, source });
  return `${safeTauriAssetUrl(`/${path}`, "misty-disk")}?${query.toString()}`;
}

export interface FolderWatch {
  id: string;
  path: string;
  entries: FileEntry[];
}

export interface FolderDelta {
  id: string;
  added: FileEntry[];
  changed: FileEntry[];
  removed: string[];
  reset?: boolean;
}

export interface FileHead {
  text: string;
  truncated: boolean;
  binary: boolean;
}

const NEEDS_CONFIRM = "needs-confirm:";

export function needsConfirm(cause: unknown): string | null {
  const message = cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";
  const at = message.indexOf(NEEDS_CONFIRM);
  return at < 0 ? null : message.slice(at + NEEDS_CONFIRM.length).trim() || "file";
}

export type IndexChange = IndexStatus;

export const fileEvents = {
  folder: "files://folder",
  progress: "files://progress",
  index: "files://index",
  devices: "files://devices",
  drives: "files://drives",
  job: "jobs://event",
} as const;

export function onFilesEvent<T>(event: string, listener: (payload: T) => void): () => void {
  if (!hasTauriInternals()) return () => {};
  let stopped = false;
  let unlisten: (() => void) | null = null;
  void getCurrentWebview()
    .listen<T>(event, ({ payload }) => {
      if (!stopped) listener(payload);
    })
    .then(
      (stop) => {
        if (stopped) stop();
        else unlisten = stop;
      },
      () => undefined,
    );
  return () => {
    stopped = true;
    unlisten?.();
  };
}
