import type { GitConflictChange, GitConflictFile } from "@misty/ui";
import type {
  GitCommitChange,
  GitCommitState,
  MistyJsonConfig,
} from "@misty/work/git/repository_types";

/** Changes to a project that answer with what undoes or continues them, as here. */
export type ProjectItemChange =
  | { action: "createFile" | "createFolder"; relative: string }
  | { action: "rename"; relative: string; name: string; expected: string }
  | { action: "undoCreate"; relative: string; expected: string; directory: boolean }
  | { action: "duplicate" | "trash"; relative: string; expected: string }
  | { action: "restoreTrash"; relative: string; receipt: string }
  | { action: "redoTrash"; relative: string; expected: string; receipt: string }
  | {
      action: "move";
      items: { relative: string; expected: string }[];
      destination: string;
      destinationExpected: string | null;
    };

/** A receipt, or one for each moved item. */
export type ProjectItemReceipt =
  string | null | { revisions: (string | null)[]; error: string | null };

export interface ProjectFoundItem {
  path: string;
  relative: string;
  isDir: boolean;
}

export interface ProjectCopiedItem {
  path: string;
  isDir: boolean;
}

/** What a repository's setup did in a new worktree. */
export interface ProjectWorktreeSetUp {
  copiedFiles: string[];
  symlinkedFiles: string[];
  setupOutput: string | null;
}

export type ProjectCommitOutcome = "applied" | "branchCreated" | "conflict" | "empty" | "aborted";

export type ProjectChangeRequest =
  | { op: "gitConflict"; path: string }
  | { op: "gitResolveConflict"; path: string; expected: string; resolution: GitConflictChange }
  | { op: "gitCommitState" }
  | { op: "gitCommitAction"; expected: GitCommitState; change: GitCommitChange }
  | { op: "changeItems"; change: ProjectItemChange }
  | { op: "findFiles"; query: string }
  | { op: "htmlPreview"; relative: string }
  | { op: "copyItem"; from: string; to: string }
  | { op: "repoScripts" }
  | { op: "trustRepoScripts"; file: string; sha256: string }
  | { op: "runRepoScript"; script: string }
  | { op: "setUpWorktree"; path: string }
  | { op: "forge"; command: string; args: Record<string, unknown> };

export type ProjectChangeResponse =
  | { kind: "gitConflict"; data: GitConflictFile | null }
  | { kind: "gitCommitState"; data: GitCommitState }
  | { kind: "gitCommitOutcome"; data: ProjectCommitOutcome }
  | { kind: "itemsChanged"; data: ProjectItemReceipt }
  | { kind: "found"; data: ProjectFoundItem[] }
  | { kind: "copied"; data: ProjectCopiedItem }
  | { kind: "repoScripts"; data: MistyJsonConfig | null }
  | { kind: "worktreeSetUp"; data: ProjectWorktreeSetUp }
  | { kind: "forge"; data: unknown };
