import { lazy, type Ref, Suspense, useImperativeHandle, useState } from "react";
import { ConfirmDeleteDialog } from "@misty-ui/desktop";
import { useOnceOpen } from "@shared/hooks/useOnceOpen";
import { removeThreadsForFolder, updateBuildThread, type BuildThread } from "./buildThreads";
import { DeleteBuildThreadDialog, RenameBuildItemDialog } from "./BuildThreadDialogs";
import {
  removeLocalRepository,
  updateLocalRepository,
  type LocalRepositoryEntry,
} from "./repositoryRegistry";

const AddProjectDialog = lazy(() =>
  import("./AddProjectDialog").then((module) => ({ default: module.AddProjectDialog })),
);

export type BuildSidebarDialogsHandle = {
  openAdd(): void;
  openRename(
    target:
      | { kind: "folder"; repo: LocalRepositoryEntry }
      | { kind: "thread"; thread: BuildThread },
  ): void;
  openDeleteThread(thread: BuildThread): void;
  openRemoveFolder(repo: LocalRepositoryEntry): void;
};

export function BuildSidebarDialogs({
  ref,
  account,
  scope,
  onAdded,
}: {
  ref: Ref<BuildSidebarDialogsHandle>;
  account: string;
  scope: string;
  onAdded(added: LocalRepositoryEntry): void;
}) {
  const [adding, setAdding] = useState(false);
  const [renaming, setRenaming] = useState<
    { kind: "folder"; repo: LocalRepositoryEntry } | { kind: "thread"; thread: BuildThread } | null
  >(null);
  const [deletingThread, setDeletingThread] = useState<BuildThread | null>(null);
  const [removingFolder, setRemovingFolder] = useState<LocalRepositoryEntry | null>(null);

  const addLoaded = useOnceOpen(adding);

  useImperativeHandle(
    ref,
    () => ({
      openAdd: () => setAdding(true),
      openRename: (target) => setRenaming(target),
      openDeleteThread: (thread) => setDeletingThread(thread),
      openRemoveFolder: (repo) => setRemovingFolder(repo),
    }),
    [],
  );

  return (
    <>
      {addLoaded ? (
        <Suspense fallback={null}>
          <AddProjectDialog
            open={adding}
            account={account}
            scope={scope}
            onClose={() => setAdding(false)}
            onAdded={onAdded}
          />
        </Suspense>
      ) : null}
      <RenameBuildItemDialog
        open={Boolean(renaming)}
        title={renaming?.kind === "folder" ? "Rename folder" : "Rename thread"}
        initialValue={
          renaming?.kind === "folder"
            ? renaming.repo.name
            : renaming?.kind === "thread"
              ? renaming.thread.title
              : ""
        }
        onClose={() => setRenaming(null)}
        onSave={(nextName) => {
          if (!renaming) return;
          if (renaming.kind === "folder") {
            updateLocalRepository(scope, renaming.repo.id, { name: nextName });
          } else {
            updateBuildThread(
              scope,
              renaming.thread.id,
              { title: nextName, customTitle: true },
              false,
            );
          }
        }}
      />
      <DeleteBuildThreadDialog
        account={account}
        scope={scope}
        thread={deletingThread}
        onClose={() => setDeletingThread(null)}
      />
      <ConfirmDeleteDialog
        open={Boolean(removingFolder)}
        onOpenChange={(open) => {
          if (!open) setRemovingFolder(null);
        }}
        title={`Remove “${removingFolder?.name ?? "workspace"}”?`}
        what="This removes the workspace and its thread list from Misty. Files on disk are not deleted."
        confirmLabel="Remove"
        onConfirm={() => {
          if (!removingFolder) return;
          removeThreadsForFolder(scope, removingFolder.id);
          removeLocalRepository(scope, removingFolder.id);
          setRemovingFolder(null);
        }}
      />
    </>
  );
}
