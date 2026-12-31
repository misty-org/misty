import { useMemo, useState, type ComponentProps } from "react";
import { FileDiff, FolderGit2, GitBranchPlus } from "lucide-react";
import { EmptyState, OptionSelect, Text } from "@misty-ui/desktop";
import { ProjectDiffsView } from "@/features/spaces/spaceScreens";
import { threadFoldersPort } from "@/shared/lib/threadFoldersPort";
import {
  canInitializeGit,
  initializeGit,
} from "@/desktop/shell/DesktopLayout/build-page/gitSetup";
import { hasPendingEditsIn } from "./files/pendingEdits";
import { readWorkspaceVersion } from "./files/workspaceFilesHelpers";
import { lastSegment, type useVerifiedFolder } from "./workspaceFolder";
import { ChatReview } from "@/desktop/shell/DesktopLayout/build-page/review/ChatReview";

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
  conversationId,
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
  /** The chat these changes belong to. Its pull request and proof stand over them. */
  conversationId?: string;
}) {
  const extraFolders = conversationId
    ? threadFoldersPort.maybe()?.getExtraFolders(conversationId)
    : undefined;

  const folderOptions = useMemo(() => {
    const primaryLabel = folder.git?.repo_name || lastSegment(checkout) || checkout;
    const seen = new Set<string>([checkout]);
    const list: Array<{ value: string; label: string; isPrimary: boolean }> = [
      { value: checkout, label: primaryLabel, isPrimary: true },
    ];
    for (const extra of extraFolders ?? []) {
      const target = extra.checkoutPath || extra.folderPath;
      if (!target || seen.has(target)) continue;
      seen.add(target);
      const base = lastSegment(extra.folderPath) || lastSegment(target) || target;
      const label = extra.worktreeBranch ? `${base} (${extra.worktreeBranch})` : base;
      list.push({ value: target, label, isPrimary: false });
    }
    return list;
  }, [checkout, extraFolders, folder.git?.repo_name]);

  const [selectedCheckout, setSelectedCheckout] = useState(checkout);
  const activeOption =
    folderOptions.find((option) => option.value === selectedCheckout) ?? folderOptions[0]!;
  const activeCheckout = activeOption.value;
  const hasMultipleFolders = folderOptions.length > 1;

  if (!hasMultipleFolders && !folder.git)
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
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {conversationId ? <ChatReview threadId={conversationId} /> : null}
      {hasMultipleFolders ? (
        <div className="flex items-center gap-2 border-b border-[var(--workbench-divider)] px-3 py-1.5">
          <Text bare tone="muted" className="shrink-0">
            <FolderGit2 aria-hidden="true" />
          </Text>
          <OptionSelect
            aria-label="Select checkout folder"
            value={activeCheckout}
            className="min-w-0 flex-1"
            options={folderOptions.map(({ value, label }) => ({ value, label }))}
            onValueChange={setSelectedCheckout}
          />
        </div>
      ) : null}
      {activeOption.isPrimary && !folder.git ? (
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
      ) : (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <ProjectDiffsView
            key={`${activeCheckout}::${paneTabId ?? "changes"}`}
            workspaceReview
            stacked={stacked}
            listOnly={listOnly}
            onOpenFileDiff={onOpenFileDiff}
            onOpenHistory={onOpenHistory}
            trackerProject={activeOption.isPrimary ? project : undefined}
            spaceId={spaceId}
            workspaceAccount={account}
            readConflictFile={readWorkspaceVersion}
            hasPendingEdits={() => hasPendingEditsIn(activeCheckout)}
            checkout={activeCheckout}
            repoLabel={activeOption.label}
            defaultBranch={activeOption.isPrimary ? (project?.repository_default_branch ?? "") : ""}
            webUrl={null}
            conversationId={conversationId}
          />
        </div>
      )}
    </div>
  );
}
