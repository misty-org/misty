import { lazy, Suspense, useCallback } from "react";
import { GitBranch } from "lucide-react";
import {
  GitBranchPicker,
  Text,
  WorkingTreeToolbar,
  type GitBranchChange,
  type WorkingTreeToolbarProps,
} from "@misty/ui";
import { repositoryForgeAPI, type GitRepoStatus } from "@/features/agents/project_repository";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { SpaceProject } from "@misty/work/tasks/task_types";

// The personal publication surface is loaded only for a known local repository
// with no remotes. No host lookup or sign-in check runs on opening a checkout.
const PublishToolbar = lazy(() =>
  import("./PublishToolbar").then(({ PublishToolbar }) => ({ default: PublishToolbar })),
);

type Props = Omit<WorkingTreeToolbarProps, "onPublish" | "branch" | "ahead" | "behind"> & {
  checkout: string;
  account?: string;
  project?: SpaceProject;
  spaceId?: string;
  status?: GitRepoStatus;
  workspaceReview?: boolean;
  loading: boolean;
  defaultBranch: string;
  onSwitch(change: GitBranchChange): void;
};

export function CheckoutToolbar({
  checkout,
  account,
  project,
  spaceId,
  status,
  workspaceReview,
  loading,
  defaultBranch,
  onSwitch,
  ...controls
}: Props) {
  const readBranches = useCallback(
    () => repositoryForgeAPI.branches(checkout, account ?? ""),
    [account, checkout],
  );
  const branch =
    account && workspaceReview ? (
      <GitBranchPicker
        branch={status?.branch || "HEAD"}
        disabled={!status || controls.busy || loading}
        load={readBranches}
        onPick={onSwitch}
      />
    ) : (
      <>
        <GitBranch aria-hidden="true" />
        <Text size="control" tone="bright" weight="medium" full>
          {status?.branch || defaultBranch || "HEAD"}
        </Text>
      </>
    );
  const toolbar = { ...controls, branch, ahead: status?.ahead, behind: status?.behind };
  const standard = <WorkingTreeToolbar {...toolbar} />;
  if (
    !account ||
    !spaceId ||
    !checkout ||
    (!workspaceReview && !project) ||
    controls.onWeb ||
    controls.busy ||
    loading ||
    status?.hasRemotes !== false ||
    status.upstream ||
    !status.branch ||
    status.branch === "HEAD" ||
    status.branch === "(detached)" ||
    status.unstaged.some((entry) => entry.status === "U") ||
    (project &&
      (project.space_id !== spaceId ||
        project.owner_user_id !== account ||
        project.archived_at ||
        project.repository_url)) ||
    !hasTauriInternals()
  )
    return standard;
  return (
    <Suspense fallback={standard}>
      <PublishToolbar
        key={JSON.stringify([
          account,
          spaceId,
          checkout,
          status.branch,
          project?.id,
          project?.revision,
        ])}
        account={account}
        spaceId={spaceId}
        folder={checkout}
        branch={status.branch}
        project={project}
        toolbar={toolbar}
      />
    </Suspense>
  );
}
