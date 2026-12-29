import { FileDiff, GitBranchPlus } from "lucide-react";
import { EmptyState } from "@misty/ui";
import { ProjectDiffsView } from "@/features/spaces/space_screens";
import type { ComponentProps } from "react";
import { canInitializeGit, initializeGit } from "@/desktop/shell/DesktopLayout/workbench/git_setup";
import { hasPendingEditsIn } from "./files/pending_edits";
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
  listOnly = false,
  onOpenFileDiff,
  onOpenHistory,
}: {
  paneTabId?: string;
  checkout: string;
  folder: NonNullable<ReturnType<typeof useVerifiedFolder>["folder"]>;
  project: ComponentProps<typeof ProjectDiffsView>["trackerProject"];
  spaceId?: string;
  account: string;
  stacked: boolean;
  listOnly?: boolean;
  onOpenFileDiff?(path: string, staged: boolean): void;
  onOpenHistory?(): void;
}) {
  if (!folder.git)
    return (
      <EmptyState
        icon={FileDiff}
        title="This folder doesn’t use Git yet"
        action={
          canInitializeGit(folder.path)
            ? {
                label: "Initialize Git",
                icon: GitBranchPlus,
                onClick: () => void initializeGit(account, folder.path),
              }
            : undefined
        }
      />
    );
  return (
    <ProjectDiffsView
      key={`${checkout}::${paneTabId ?? "changes"}`}
      workspaceReview
      stacked={stacked}
      listOnly={listOnly}
      onOpenFileDiff={onOpenFileDiff}
      onOpenHistory={onOpenHistory}
      trackerProject={project}
      spaceId={spaceId}
      workspaceAccount={account}
      readConflictFile={readWorkspaceVersion}
      hasPendingEdits={() => hasPendingEditsIn(checkout)}
      checkout={checkout}
      repoLabel={folder.git.repo_name}
      defaultBranch={project?.repository_default_branch ?? ""}
      webUrl={null}
    />
  );
}
