import type { GitConflictChange, GitConflictFile } from "@misty/ui";
import type { GitCommitChange, GitCommitState } from "@/features/agents/project_repository";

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

export type ProjectCommitOutcome = "applied" | "branchCreated" | "conflict" | "empty" | "aborted";

export type ProjectChangeRequest =
  | { op: "gitConflict"; path: string }
  | { op: "gitResolveConflict"; path: string; expected: string; resolution: GitConflictChange }
  | { op: "gitCommitState" }
  | { op: "gitCommitAction"; expected: GitCommitState; change: GitCommitChange }
  | { op: "changeItems"; change: ProjectItemChange }
  | { op: "forge"; command: string; args: Record<string, unknown> };

export type ProjectChangeResponse =
  | { kind: "gitConflict"; data: GitConflictFile | null }
  | { kind: "gitCommitState"; data: GitCommitState }
  | { kind: "gitCommitOutcome"; data: ProjectCommitOutcome }
  | { kind: "itemsChanged"; data: ProjectItemReceipt }
  | { kind: "forge"; data: unknown };
