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
import type { SpaceTeam } from "@misty/work/tasks/task_types";

// The personal publication surface is loaded only for a known local repository
// with no remotes. No host lookup or sign-in check runs on opening a checkout.
const PublishToolbar = lazy(() =>
  import("./PublishToolbar").then(({ PublishToolbar }) => ({ default: PublishToolbar })),
);

type Props = Omit<WorkingTreeToolbarProps, "onPublish" | "branch" | "ahead" | "behind"> & {
  checkout: string;
  account?: string;
  team?: SpaceTeam;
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
  team,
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
    (!workspaceReview && !team) ||
    controls.onWeb ||
    controls.busy ||
    loading ||
    status?.hasRemotes !== false ||
    status.upstream ||
    !status.branch ||
    status.branch === "HEAD" ||
    status.branch === "(detached)" ||
    status.unstaged.some((entry) => entry.status === "U") ||
    (team &&
      (team.space_id !== spaceId ||
        team.owner_user_id !== account ||
        team.archived_at ||
        team.repository_url)) ||
    !hasTauriInternals()
  )
    return standard;
  return (
    <Suspense fallback={standard}>
      <PublishToolbar
        key={JSON.stringify([account, spaceId, checkout, status.branch, team?.id, team?.revision])}
        account={account}
        spaceId={spaceId}
        folder={checkout}
        branch={status.branch}
        team={team}
        toolbar={toolbar}
      />
    </Suspense>
  );
}
