// Made from the Rust types by `cargo test registered_ops`; don't edit by hand.

import type { Media } from "./sources";

// prettier-ignore
export type FinderTag = {
  name: string,
  color: number,
};
// prettier-ignore
export type FileKind = "folder" | "file" | "link" | "package";
// prettier-ignore
export type FileEntry = {
  name: string,
  path: string,
  kind: FileKind,
  size: number,
  modifiedMs: number,
  createdMs: number,
  /**
 * When it came to its folder. Only macOS keeps that,
  and not on every drive.
 */
addedMs?: number,
  hidden: boolean,
  ext?: string,
  linkTarget?: string,
  onlineOnly?: boolean,
  tags?: Array<FinderTag>,
};
// prettier-ignore
export type Dimensions = {
  width: number,
  height: number,
};
// prettier-ignore
export type FileInfo = {
  entry: FileEntry,
  kindLabel: string,
  parent: string,
  permissions: string,
  owner?: string,
  ownedByYou: boolean,
  dimensions?: Dimensions,
  defaultApp?: string,
};
// prettier-ignore
export type FileHead = {
  text: string,
  truncated: boolean,
  binary: boolean,
};
// prettier-ignore
export type Listing = {
  path: string,
  entries: Array<FileEntry>,
};
// prettier-ignore
export type ListInput = {
  path: string,
  hidden: boolean,
};
// prettier-ignore
export type PathInput = {
  path: string,
};
// prettier-ignore
export type HeadInput = {
  path: string,
  limit: number,
};
// prettier-ignore
export type MakeInput = {
  dir: string,
  name: string,
};
// prettier-ignore
export type RenameInput = {
  path: string,
  name: string,
};
// prettier-ignore
export type PathsInput = {
  paths: Array<string>,
};
// prettier-ignore
export type Conflict = {
  source: string,
  existing: FileEntry,
};
// prettier-ignore
export type Failure = {
  path: string,
  error: string,
  /**
 * Tells an error another computer has a code for from the others.
 */
code?: string,
};
// prettier-ignore
export type TransferResult = {
  created: Array<string>,
  failed: Array<Failure>,
  cancelled: boolean,
};
// prettier-ignore
export type Deleted = {
  failed: Array<Failure>,
  cancelled: boolean,
};
// prettier-ignore
export type TrashedItem = {
  id: string,
  name: string,
  originalPath: string,
  trashedPath: string,
  trashedAt: number,
  kind: FileKind,
  size: number,
};
// prettier-ignore
export type At = "before" | "after";
// prettier-ignore
export type Letters = "same" | "lower" | "upper" | "title" | "sentence";
// prettier-ignore
export type DateFrom = "modified" | "created" | "taken";
// prettier-ignore
export type Numbering = {
  start: number,
  step: number,
  digits: number,
  at: At,
};
// prettier-ignore
export type Dating = {
  from: DateFrom,
  at: At,
};
// prettier-ignore
export type Steps = {
  find: string,
  replace: string,
  case: boolean,
  pattern: boolean,
  letters: Letters,
  prefix: string,
  suffix: string,
  date: Dating | null,
  number: Numbering | null,
};
// prettier-ignore
export type Typed = {
  path: string,
  name: string,
};
// prettier-ignore
export type RenameRule = {
  "kind": "replace",
  find: string,
  replace: string,
  } | { "kind": "add",
  text: string,
  at: At,
  } | { "kind": "format",
  base: string,
  start: number,
  at: At,
  } | { "kind": "steps",
  steps: Steps,
  typed: Array<Typed>,
};
// prettier-ignore
export type RenamePreview = {
  from: string,
  to: string,
  clash: boolean,
  problem?: string,
};
// prettier-ignore
export type NoInput = Record<string, never>;
// prettier-ignore
export type IdsInput = {
  ids: Array<string>,
};
// prettier-ignore
export type ConflictsInput = {
  sources: Array<string>,
  dir: string,
};
// prettier-ignore
export type RenameManyInput = {
  paths: Array<string>,
  rule: RenameRule,
};
// prettier-ignore
export type TagsInput = {
  paths: Array<string>,
  tags: Array<FinderTag>,
};
// prettier-ignore
export type NameInput = {
  name: string,
};
// prettier-ignore
export type StarInput = {
  paths: Array<string>,
  on: boolean,
};
// prettier-ignore
export type FolderSize = {
  bytes: number,
  items: number,
};
// prettier-ignore
export type DuplicateGroup = {
  size: number,
  hash: string,
  paths: Array<string>,
};
// prettier-ignore
export type CompareState = "same" | "changed" | "only-left" | "only-right";
// prettier-ignore
export type CompareRow = {
  relative: string,
  state: CompareState,
  folder: boolean,
  leftSize?: number,
  rightSize?: number,
};
// prettier-ignore
export type DirInput = {
  dir: string,
};
// prettier-ignore
export type CompareInput = {
  left: string,
  right: string,
};
// prettier-ignore
export type FreeSpace = {
  free: number,
  total: number,
};
// prettier-ignore
export type UndoState = {
  undo?: string,
  redo?: string,
};
// prettier-ignore
export type Move = {
  from: string,
  to: string,
  name: string,
  replace: boolean,
};
// prettier-ignore
export type Plan = {
  moves: Array<Move>,
  skipped: Array<string>,
  trashAfter: Array<string>,
};
// prettier-ignore
export type OrganizeBy = "taken" | "modified" | "kind" | "extension";
// prettier-ignore
export type Period = "year" | "month" | "day";
// prettier-ignore
export type MergePolicy = "skip" | "replace" | "keep-both" | "keep-newer";
// prettier-ignore
export type OrganizeInput = {
  dir: string,
  by: OrganizeBy,
  period: Period,
};
// prettier-ignore
export type MergeInput = {
  from: string,
  into: string,
  policy: MergePolicy,
};
// prettier-ignore
export type AttributesInput = {
  path: string,
  mode?: number,
  modifiedMs?: number,
  hidden?: boolean,
};
// prettier-ignore
export type SizePart = {
  name: string,
  path: string,
  folder: boolean,
  bytes: number,
  items: number,
};
// prettier-ignore
export type CollectionInput = {
  kind: string,
};
// prettier-ignore
export type Speed = {
  writeMbps: number,
  readMbps: number,
};
// prettier-ignore
export type TextFile = {
  text: string,
  stamp: string,
};
// prettier-ignore
export type SaveTextInput = {
  path: string,
  text: string,
  stamp: string,
};
// prettier-ignore
export type SaveTextAsInput = {
  dir: string,
  name: string,
  text: string,
  like: string,
};
// prettier-ignore
export type ArchiveItem = {
  path: string,
  kind: FileKind,
  size: number,
  modifiedMs?: number,
  locked: boolean,
};
// prettier-ignore
export type ArchiveLook = {
  items: Array<ArchiveItem>,
  leftOut: number,
  cut: boolean,
};
// prettier-ignore
export type HeadInsideInput = {
  path: string,
  item: string,
  limit: number,
};
// prettier-ignore
export type ExtractSomeInput = {
  path: string,
  items: Array<string>,
};
// prettier-ignore
export type Doubt = "unknown" | "gone" | "taken";
// prettier-ignore
export type PutBackDoubt = {
  id: string,
  name: string,
  folder: string,
  why: Doubt,
};

// prettier-ignore
export type FileOps = {
  "files.list": { input: ListInput; output: Listing };
  "files.info": { input: PathInput; output: FileInfo };
  "files.read_head": { input: HeadInput; output: FileHead };
  "files.create_folder": { input: MakeInput; output: FileEntry };
  "files.create_file": { input: MakeInput; output: FileEntry };
  "files.rename": { input: RenameInput; output: FileEntry };
  "files.duplicate": { input: PathsInput; output: Array<string> };
  "files.conflicts": { input: ConflictsInput; output: Array<Conflict> };
  "files.checksum": { input: PathInput; output: string };
  "files.make_link": { input: PathInput; output: string };
  "files.rename_preview": { input: RenameManyInput; output: Array<RenamePreview> };
  "files.rename_many": { input: RenameManyInput; output: TransferResult };
  "files.set_tags": { input: TagsInput; output: null };
  "files.tagged": { input: NameInput; output: Array<FileEntry> };
  "files.trash": { input: PathsInput; output: Array<TrashedItem> };
  "files.trashed": { input: NoInput; output: Array<TrashedItem> };
  "files.put_back": { input: IdsInput; output: TransferResult };
  "files.delete_trashed": { input: IdsInput; output: Array<Failure> };
  "files.starred": { input: NoInput; output: Array<FileEntry> };
  "files.star": { input: StarInput; output: null };
  "files.recent": { input: NoInput; output: Array<FileEntry> };
  "files.note_recent": { input: PathInput; output: null };
  "files.folder_size": { input: PathInput; output: FolderSize };
  "files.duplicates": { input: DirInput; output: Array<DuplicateGroup> };
  "files.compare": { input: CompareInput; output: Array<CompareRow> };
  "files.delete_now": { input: PathsInput; output: Deleted };
  "files.extract": { input: PathInput; output: string };
  "files.compress": { input: PathsInput; output: string };
  "files.free_space": { input: PathInput; output: FreeSpace };
  "files.undo_state": { input: NoInput; output: UndoState };
  "files.undo": { input: NoInput; output: UndoState };
  "files.redo": { input: NoInput; output: UndoState };
  "files.media": { input: PathInput; output: Media | null };
  "files.organize_plan": { input: OrganizeInput; output: Plan };
  "files.flatten_plan": { input: DirInput; output: Plan };
  "files.merge_plan": { input: MergeInput; output: Plan };
  "files.set_attributes": { input: AttributesInput; output: FileEntry };
  "files.size_tree": { input: PathInput; output: Array<SizePart> };
  "files.collection": { input: CollectionInput; output: Array<FileEntry> };
  "files.speed_test": { input: PathInput; output: Speed };
  "files.read_text": { input: PathInput; output: TextFile };
  "files.save_text": { input: SaveTextInput; output: TextFile };
  "files.save_text_as": { input: SaveTextAsInput; output: FileEntry };
  "files.look_inside": { input: PathInput; output: ArchiveLook };
  "files.head_inside": { input: HeadInsideInput; output: FileHead };
  "files.extract_some": { input: ExtractSomeInput; output: string };
  "files.put_back_doubts": { input: IdsInput; output: Array<PutBackDoubt> };
  "files.paste_new": { input: DirInput; output: string };
};
