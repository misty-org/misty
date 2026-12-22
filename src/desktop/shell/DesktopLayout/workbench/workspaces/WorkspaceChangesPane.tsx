import { FileDiff } from "lucide-react";
import { EmptyState } from "@misty/ui";
import { ProjectDiffsView } from "@/features/spaces/tasks/ProjectDiffsView";
import type { ComponentProps } from "react";
import { useWorkspaceDrafts } from "./files/workspace_drafts";
import { readWorkspaceVersion } from "./files/workspace_files";
import type { useVerifiedFolder } from "./workspace_folder";

/** What changed in the workspace's checkout. */
export function WorkspaceChangesPane({
  paneTabId,
  checkout,
  folder,
  project,
  spaceId,
  account,
  stacked,
}: {
  paneTabId?: string;
  checkout: string;
  folder: NonNullable<ReturnType<typeof useVerifiedFolder>["folder"]>;
  project: ComponentProps<typeof ProjectDiffsView>["trackerProject"];
  spaceId?: string;
  account: string;
  stacked: boolean;
}) {
  if (!folder.git) return <EmptyState icon={FileDiff} title="This folder isn’t a Git checkout" />;
  return (
    <ProjectDiffsView
      key={`${checkout}::${paneTabId ?? "changes"}`}
      workspaceReview
      stacked={stacked}
      trackerProject={project}
      spaceId={spaceId}
      workspaceAccount={account}
      readConflictFile={readWorkspaceVersion}
      hasPendingEdits={() =>
        [...useWorkspaceDrafts.getState().drafts.values()].some(
          (draft) => draft.owner.root === checkout,
        )
      }
      checkout={checkout}
      repoLabel={folder.git.repo_name}
      defaultBranch={project?.repository_default_branch ?? ""}
      webUrl={null}
    />
  );
}
