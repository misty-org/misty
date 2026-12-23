import { folderOn } from "@/shared/lib/remote_folder";
import type {
  ProjectAccessClient,
  ProjectGitMutationResult,
  ProjectGitPreviewRequest,
} from "./project_access";

/** One Git action, as its preview describes it. */
export interface GitActionRequest {
  preview: ProjectGitPreviewRequest;
  /** The new message for an amend. */
  message?: string;
}

/** The address other views know this project by, for telling them it changed. */
export function checkoutOf({ target }: ProjectAccessClient): string {
  if (target.kind === "local") return target.root;
  const name = target.kind === "device" ? target.deviceId : target.remote;
  return folderOn(`${target.kind}:${name}`, target.root);
}

interface GitActionWords {
  confirm: string;
  danger?: boolean;
  /** It writes files, so unsaved editor changes have to be settled first. */
  changesFiles?: boolean;
}

export function gitActionWords(preview: ProjectGitPreviewRequest): GitActionWords {
  switch (preview.kind) {
    case "amend":
      return { confirm: "Amend commit", changesFiles: preview.stageAll };
    case "merge":
      return { confirm: preview.squash ? "Squash" : "Merge", changesFiles: true };
    case "rebase":
      return { confirm: "Rebase", changesFiles: true };
    case "reset":
      return {
        confirm: "Reset",
        danger: preview.mode === "hard",
        changesFiles: preview.mode === "hard",
      };
    case "cherryPick":
      return { confirm: "Cherry-pick", changesFiles: true };
    case "revert":
      return { confirm: "Revert", changesFiles: true };
    case "undo":
      return { confirm: "Undo" };
    case "bisectStart":
      return { confirm: "Start bisect", changesFiles: true };
    case "deleteBranch":
      return { confirm: "Delete branch", danger: true };
    case "renameBranch":
      return { confirm: "Rename branch" };
    case "deleteTag":
      return { confirm: "Delete tag", danger: true };
    case "removeRemote":
      return { confirm: "Remove remote", danger: true };
    case "dropStash":
      return { confirm: "Drop stash", danger: true };
    case "forcePush":
      return { confirm: "Force push", danger: true };
    case "worktreeAdd":
      return { confirm: "Add worktree" };
    case "worktreeRemove":
      return { confirm: "Remove worktree", danger: true };
  }
}

function files(count: number) {
  return `${count} file${count === 1 ? "" : "s"}`;
}

function done(preview: ProjectGitPreviewRequest, result: ProjectGitMutationResult): string {
  switch (preview.kind) {
    case "amend":
      return "Amended the last commit.";
    case "merge":
      if (result.conflictedFiles.length > 0) {
        return `Resolve ${files(result.conflictedFiles.length)}, then ${preview.squash ? "commit" : "continue the merge"}.`;
      }
      if (result.outcome === "upToDate") return "There was nothing to merge.";
      return preview.squash
        ? `Staged the changes from ${preview.source}. Commit when you’re ready.`
        : `Merged ${preview.source}.`;
    case "cherryPick":
    case "revert":
      return result.conflictedFiles.length > 0
        ? `Resolve ${files(result.conflictedFiles.length)}, then continue.`
        : (result.outcome ?? "Done.");
    case "deleteBranch":
      return `Deleted branch ${preview.name}.`;
    case "renameBranch":
      return `Renamed ${preview.oldName} to ${preview.newName}.`;
    case "deleteTag":
      return `Deleted tag ${preview.name}.`;
    case "removeRemote":
      return `Removed remote ${preview.name}.`;
    case "dropStash":
      return "Dropped the stash.";
    case "forcePush":
      return "Force pushed.";
    default:
      return result.outcome ?? "Done.";
  }
}

/** Runs what the person reviewed. `token` ties it to that preview. */
export async function runGitAction(
  access: ProjectAccessClient,
  { preview, message }: GitActionRequest,
  token?: string,
): Promise<{ said: string; result: ProjectGitMutationResult }> {
  const run = async (): Promise<ProjectGitMutationResult> => {
    switch (preview.kind) {
      case "amend":
        return access.gitCommitAmend(message || null, preview.stageAll);
      case "merge":
        return access.gitMerge(preview.source, preview);
      case "rebase":
        return access.gitRebaseStart(preview.onto, [], preview.branch);
      case "reset":
        return access.gitReset(preview.target, preview.mode);
      case "cherryPick":
        return access.gitCherryPick(preview.sha);
      case "revert":
        return access.gitRevert(preview.sha);
      case "undo":
        return access.gitRecoveryUndo(preview.id, token);
      case "deleteBranch":
        return access.gitBranchDelete(preview.name, preview.force);
      case "renameBranch":
        return access.gitBranchRename(preview.oldName, preview.newName);
      case "deleteTag":
        return access.gitTagDelete(preview.name);
      case "removeRemote":
        return access.gitRemoteRemove(preview.name);
      case "dropStash":
        return access.gitStashDrop(preview.index, token);
      case "forcePush":
        return access.gitPushSafe({
          remote: preview.remote,
          branch: preview.branch,
          forceWithLease: true,
          expectedRemoteSha: token,
        });
      case "worktreeRemove":
        return access.gitWorktreeRemove(preview.path, preview.force);
      case "worktreeAdd":
        await access.gitWorktreeAdd(preview.path, preview.branch, preview.createBranch);
        return { outcome: `Added ${preview.path}.`, conflictedFiles: [], paused: false };
      case "bisectStart": {
        const status = await access.gitBisectStart(preview.bad, preview.good);
        return {
          outcome: status.message ?? "Started the bisect.",
          conflictedFiles: [],
          paused: false,
        };
      }
    }
  };
  const result = await run();
  return { said: done(preview, result), result };
}
