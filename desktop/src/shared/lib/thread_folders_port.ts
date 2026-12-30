import { createPort } from "./seams";

export interface ThreadExtraFolderSummary {
  id: string;
  folderId: string;
  folderPath: string;
  checkoutPath: string;
  worktreeMode: "local" | "worktree" | "existing_worktree" | "machine";
  worktreeBranch?: string;
}

export interface ThreadBranchOwner {
  threadId: string;
  title: string;
  engine?: string;
}

export interface ThreadFoldersPort {
  getPrimaryFolder?(conversationId: string): string | undefined;
  getExtraFolders(conversationId: string): ThreadExtraFolderSummary[];
  openManageFolders(conversationId: string): void;
  findOwnerForBranch?(repoPath: string, branch: string): ThreadBranchOwner | undefined;
}

export const threadFoldersPort = createPort<ThreadFoldersPort>("threadFolders");
