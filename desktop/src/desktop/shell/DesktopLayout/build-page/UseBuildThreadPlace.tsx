import { useState } from "react";
import { PublishRepositoryNow, usePublishableBranch } from "@/features/spaces/space_screens";
import { updateBuildThread } from "./build_threads";
import { buildPlaceSegments } from "./BuildPlaceSegments";
import { canInitializeGit, initializeGit } from "./git_setup";

/** Where a thread works, for the line under its composer, and the dialog that publishes its branch. */
export function useBuildThreadPlace({
  account,
  scope,
  thread,
  spaceId,
  folder,
  folderName,
  disabled,
  existingWorktrees,
  onPullRequest,
  folderActions,
}: {
  account: string;
  scope: string;
  spaceId?: string;
} & Pick<
  Parameters<typeof buildPlaceSegments>[0],
  | "thread"
  | "folder"
  | "folderName"
  | "disabled"
  | "existingWorktrees"
  | "onPullRequest"
  | "folderActions"
>) {
  const publishBranch = usePublishableBranch(folder);
  const [publishing, setPublishing] = useState<{ folder: string; branch: string }>();
  const place = buildPlaceSegments({
    thread,
    folder,
    folderName,
    disabled,
    existingWorktrees,
    scope,
    onSelectExistingWorktree: (wt) =>
      updateBuildThread(
        scope,
        thread.id,
        {
          worktreeMode: "existing_worktree",
          checkoutPath: wt.path,
          worktreeBranch: wt.branch?.replace(/^refs\/heads\//, "") || undefined,
          baseBranch: undefined,
          carryUncommitted: false,
        },
        false,
      ),
    onInitializeGit:
      folder && canInitializeGit(folder.path)
        ? () => void initializeGit(account, folder.path)
        : undefined,
    onPublish:
      folder && publishBranch && spaceId
        ? () => setPublishing({ folder: folder.path, branch: publishBranch })
        : undefined,
    onPullRequest,
    folderActions,
  });
  const publishDialog =
    publishing && spaceId ? (
      <PublishRepositoryNow
        account={account}
        spaceId={spaceId}
        folder={publishing.folder}
        branch={publishing.branch}
        onClose={() => setPublishing(undefined)}
      />
    ) : null;
  return { place, publishDialog };
}
