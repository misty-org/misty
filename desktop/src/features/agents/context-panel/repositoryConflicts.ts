import type { GitConflictChange, GitConflictFile } from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";

export type ConflictTarget = {
  folder: string;
  account: string;
  path: string;
};

export const repositoryConflictAPI = {
  inspect: (target: ConflictTarget) => invoke<GitConflictFile>("repo_git_conflict", { ...target }),
  change: (target: ConflictTarget, expected: string, resolution: GitConflictChange) =>
    invoke<GitConflictFile | null>("repo_git_resolve_conflict", {
      ...target,
      expected,
      resolution,
    }),
  // A Projects association may point to an unlinked folder. Never grant
  // a broader root or carry a folder choice over to a different owner.
  async link({ account, folder }: ConflictTarget, space: string, current: () => boolean) {
    const proposed = await invoke<string>("space_folder_grant_scope", { path: folder });
    if (!current()) return false;
    if (proposed !== folder) throw new Error("Choose an already linked checkout.");
    const selected = await invoke<string | null>("space_folder_grant", {
      account,
      space,
      path: folder,
    });
    return current() && selected === folder;
  },
};
