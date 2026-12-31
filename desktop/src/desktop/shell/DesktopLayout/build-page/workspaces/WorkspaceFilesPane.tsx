import { useEffect, useMemo, useRef, type ComponentProps } from "react";
import { FolderSearch } from "lucide-react";
import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { WorkspaceFiles } from "./files/WorkspaceFiles";
import type { useWorkspaceFileTarget } from "./files/workspaceFileTarget";
import { beginWorkspaceReview, createWorkspaceReview } from "./files/workspaceReview";
import type { useVerifiedFolder } from "./workspaceFolder";

/** Stands in for a tool that needs the workspace's folder while it has none. */
export function UnlinkedFolder({
  what,
  checking,
  onEdit,
}: {
  what: string;
  checking: boolean;
  onEdit(): void;
}) {
  if (checking) return <PaneLoading label="Checking the folder" />;
  return (
    <EmptyState
      icon={FolderSearch}
      title={`Link a folder to see its ${what}`}
      action={{ label: "Edit workspace", onClick: onEdit }}
    />
  );
}

/** The workspace's files. Extra Files tabs keep their own view and leave commands to the first. */
export function WorkspaceFilesPane({
  paneTabId,
  explorer,
  folder,
  commandsRef,
  scope,
  workspaceId,
  account,
  name,
  stacked,
  onReview,
}: {
  paneTabId?: string;
  explorer: ReturnType<typeof useWorkspaceFileTarget>;
  folder: NonNullable<ReturnType<typeof useVerifiedFolder>["folder"]>;
  commandsRef: ComponentProps<typeof WorkspaceFiles>["commandsRef"];
  scope: string;
  workspaceId: string;
  account: string;
  name: string;
  stacked: boolean;
  /** Custom destination for file review notes; pass `null` to disable review (e.g. read-only). */
  onReview?: ((prompt: string) => void) | null;
}) {
  const review = useMemo(
    () =>
      onReview === null
        ? undefined
        : onReview
          ? createWorkspaceReview((_owner, prompt) => onReview(prompt))
          : beginWorkspaceReview,
    [onReview],
  );
  const request = explorer.request;
  if (!request) return <OpenFiles onOpen={() => explorer.browse()} />;
  if (!explorer.viewId || !explorer.history) return <PaneLoading label="Restore workspace tabs" />;
  const isExtra = Boolean(paneTabId && paneTabId !== "files");
  const viewId = isExtra ? `${explorer.viewId}::${paneTabId}` : explorer.viewId;
  return (
    <WorkspaceFiles
      key={JSON.stringify([account, viewId, request.root])}
      commandsRef={isExtra ? undefined : commandsRef}
      git={!!folder.git && folder.path === request.root}
      scope={scope}
      workspaceId={workspaceId}
      viewId={viewId}
      root={request.root}
      account={account}
      name={name}
      stacked={stacked}
      review={review}
      memory={isExtra ? undefined : explorer.history.memory}
      history={explorer.history}
      target={isExtra ? undefined : request.target}
      onRead={explorer.history.remember}
    />
  );
}

/** Files opens on the workspace's folder the first time it is picked. */
function OpenFiles({ onOpen }: { onOpen(): void }) {
  const open = useRef(onOpen);
  useEffect(() => open.current(), []);
  return <PaneLoading label="Opening files" />;
}
