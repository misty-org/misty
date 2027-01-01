import { lazy, Suspense, useCallback } from "react";
import { GitBranch } from "lucide-react";
import {
  GitBranchPicker,
  Text,
  WorkingTreeToolbar,
  type GitBranchChange,
  type WorkingTreeToolbarProps,
} from "@misty-ui/desktop";
import { repositoryForgeAPI, type GitRepoStatus } from "@features/agents/projectRepository";
import { hasTauriInternals } from "@shared/platform/tauri";
import { publishable } from "./publishable";

// The personal publication surface is loaded only for a known local repository
// with no remotes. No host lookup or sign-in check runs on opening a checkout.
const PublishToolbar = lazy(() =>
  import("./PublishToolbar").then(({ PublishToolbar }) => ({ default: PublishToolbar })),
);

type Props = Omit<WorkingTreeToolbarProps, "onPublish" | "branch" | "ahead" | "behind"> & {
  checkout: string;
  account?: string;
  spaceId?: string;
  status?: GitRepoStatus;
  loading: boolean;
  defaultBranch: string;
  onSwitch(change: GitBranchChange): void;
};

export function CheckoutToolbar({
  checkout,
  account,
  spaceId,
  status,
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
    account ? (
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
    controls.busy ||
    loading ||
    !publishable(status) ||
    !hasTauriInternals()
  )
    return standard;
  return (
    <Suspense fallback={standard}>
      <PublishToolbar
        key={JSON.stringify([account, spaceId, checkout, status.branch])}
        account={account}
        spaceId={spaceId}
        folder={checkout}
        branch={status.branch}
        toolbar={toolbar}
      />
    </Suspense>
  );
}
