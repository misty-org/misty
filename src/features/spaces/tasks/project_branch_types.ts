import { diffFilesFromPatch } from "@misty/ui";

export interface BranchView {
  name: string;
  commit: string;
  summary: string;
  author: string;
  time: number;
  ahead: number;
  behind: number;
  mine: boolean;
}

export interface LiveFile {
  path: string;
  before: string | null;
  after: string | null;
  conflicts: { branch: string; lines: number[] }[];
}

export interface RepoView {
  path: string;
  branches: BranchView[];
}

export interface PointerFile {
  path: string;
  id: string;
  version: number;
}

export interface BranchDiff {
  patch: string;
  working: boolean;
  pointers: PointerFile[];
}

export interface BranchComment {
  id: number;
  reply_to: number | null;
  author: string;
  path: string;
  side: "old" | "new";
  line: number;
  text: string;
  created_at: string;
}

export type Load =
  | { kind: "loading" }
  | { kind: "failed"; message: string }
  | { kind: "none" }
  | { kind: "ready"; repo: RepoView };

export const timeFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
export const fullFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "full",
  timeStyle: "short",
});

export function splitPatch(patch: string) {
  const parts = patch.split(/^(?=diff --git )/m).filter((part) => part.startsWith("diff --git "));
  return parts.map((part, index) => ({ part, file: diffFilesFromPatch(part)[0], index }));
}

export interface PresenceLine {
  user_id: string;
  branch: string;
  files: string[];
}

export function filesLine(files: string[]) {
  const names = files.map((file) => file.split("/").pop() ?? file);
  if (names.length <= 3) return names.join(", ");
  return `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
}
