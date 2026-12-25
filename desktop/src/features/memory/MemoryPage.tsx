import { useEffect, useMemo, useState } from "react";
import { Lock, Plus, RefreshCw, Trash2 } from "lucide-react";
import {
  ActionBar,
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  Field,
  FieldError,
  FramedBar,
  FramedPage,
  Input,
  ListRow,
  MemoryTree,
  MenuItem,
  PaneLoading,
  SearchField,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  Textarea,
  notify,
  type MemoryTreeNode as UiMemoryTreeNode,
} from "@misty/ui";
import { buildMemoryTree, type MemorySpaceSummary } from "@misty/work/memory/memory_tree";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { MemoryFileInspector } from "./MemoryFileInspector";
import { DepartedFilesBanner, MemoryTrashSection } from "./MemoryTrashSection";
import { useMemoryStore } from "./memory_store";
import {
  extractFileIdFromNodeId,
  extractFolderPrefix,
  toUiMemoryTreeNode,
} from "./memory_tree_adapter";

export function MemoryPage({ initialSpaceId }: { initialSpaceId?: string } = {}) {
  const { user } = useAuth();
  const currentUserId = user?.id ?? "";
  const storeSpaces = useSpacesStore((state) => state.spaces);

  const activeSpaceId = useMemoryStore((state) => state.activeSpaceId);
  const files = useMemoryStore((state) => state.files);
  const selectedFileId = useMemoryStore((state) => state.selectedFileId);
  const highlightedNodeId = useMemoryStore((state) => state.highlightedNodeId);
  const zoomedNodeId = useMemoryStore((state) => state.zoomedNodeId);
  const versionsByFileId = useMemoryStore((state) => state.versionsByFileId);
  const versionsLoadingId = useMemoryStore((state) => state.versionsLoadingId);
  const searchQuery = useMemoryStore((state) => state.searchQuery);
  const searchHits = useMemoryStore((state) => state.searchHits);
  const searching = useMemoryStore((state) => state.searching);
  const loading = useMemoryStore((state) => state.loading);
  const mutating = useMemoryStore((state) => state.mutating);
  const error = useMemoryStore((state) => state.error);

  const load = useMemoryStore((state) => state.load);
  const setActiveSpace = useMemoryStore((state) => state.setActiveSpace);
  const setZoomedNode = useMemoryStore((state) => state.setZoomedNode);
  const selectFile = useMemoryStore((state) => state.selectFile);
  const search = useMemoryStore((state) => state.search);
  const jumpToSearchHit = useMemoryStore((state) => state.jumpToSearchHit);
  const saveFile = useMemoryStore((state) => state.saveFile);
  const moveFile = useMemoryStore((state) => state.moveFile);
  const checkFile = useMemoryStore((state) => state.checkFile);
  const setPublic = useMemoryStore((state) => state.setPublic);
  const makeFolderAllPrivate = useMemoryStore((state) => state.makeFolderAllPrivate);
  const trashFile = useMemoryStore((state) => state.trashFile);
  const restoreFile = useMemoryStore((state) => state.restoreFile);
  const emptyTrash = useMemoryStore((state) => state.emptyTrash);
  const undoToVersion = useMemoryStore((state) => state.undoToVersion);

  const [newFileOpen, setNewFileOpen] = useState(false);
  const [newPath, setNewPath] = useState("");
  const [newContent, setNewContent] = useState("");
  const [createError, setCreateError] = useState("");

  const firstSpaceId = storeSpaces[0]?.id ?? "";

  useEffect(() => {
    void load(initialSpaceId || firstSpaceId || undefined);
  }, [load, initialSpaceId, firstSpaceId]);

  const spaceSummaries = useMemo<MemorySpaceSummary[]>(() => {
    const map = new Map<string, MemorySpaceSummary>();
    for (const space of storeSpaces) {
      map.set(space.id, { id: space.id, name: space.name });
    }
    for (const file of files) {
      if (file.space_id && !map.has(file.space_id)) {
        map.set(file.space_id, { id: file.space_id, name: file.space_id });
      }
    }
    return [...map.values()];
  }, [storeSpaces, files]);

  const workTrees = useMemo(
    () => buildMemoryTree(spaceSummaries, files, currentUserId),
    [spaceSummaries, files, currentUserId],
  );

  const uiRoots = useMemo(() => workTrees.map(toUiMemoryTreeNode), [workTrees]);

  const resolvedSpaceId = activeSpaceId || workTrees[0]?.path || "";
  const activeUiRoot =
    uiRoots.find((root) => root.id === `space:${resolvedSpaceId}`) ?? uiRoots[0] ?? null;

  const switcherSpaces = useMemo(
    () =>
      workTrees.map((node) => ({
        id: node.path,
        name: node.name,
      })),
    [workTrees],
  );

  const selectedFile = useMemo(
    () => files.find((file) => file.id === selectedFileId && file.trashed_at === null) ?? null,
    [files, selectedFileId],
  );

  const trashedFiles = useMemo(
    () => files.filter((file) => file.trashed_at !== null && file.owner_user_id === currentUserId),
    [files, currentUserId],
  );

  const departedFiles = useMemo(
    () =>
      files.filter(
        (file) =>
          file.trashed_at === null &&
          file.owner_user_id === currentUserId &&
          (file.departed_at !== null || file.space_id === null),
      ),
    [files, currentUserId],
  );

  const selectedSpace = storeSpaces.find((space) => space.id === selectedFile?.space_id);
  const selectedSpaceName =
    selectedSpace?.name ||
    spaceSummaries.find((space) => space.id === selectedFile?.space_id)?.name ||
    "this Space";

  const createNewFile = async () => {
    const targetSpace =
      resolvedSpaceId && resolvedSpaceId !== "departed"
        ? resolvedSpaceId
        : (spaceSummaries[0]?.id ?? "");
    const cleanPath = newPath.trim().replace(/^\/+/, "");
    if (!targetSpace) {
      setCreateError("Join or create a Space before adding memory files.");
      return;
    }
    if (!cleanPath) {
      setCreateError("Give the memory file a path, such as notes/setup.md.");
      return;
    }
    setCreateError("");
    try {
      const created = await saveFile({
        space_id: targetSpace,
        path: cleanPath.endsWith(".md") ? cleanPath : `${cleanPath}.md`,
        content: newContent,
        origin: "you",
      });
      setNewPath("");
      setNewContent("");
      setNewFileOpen(false);
      selectFile(created.id);
    } catch (reason) {
      setCreateError(errorText(reason));
    }
  };

  const renderNodeMenu = (node: UiMemoryTreeNode) => {
    const folderTarget = extractFolderPrefix(node.id);
    if (folderTarget && folderTarget.spaceId !== "departed") {
      return (
        <MenuItem
          icon={Lock}
          label="Make all private"
          onSelect={() => {
            void makeFolderAllPrivate(folderTarget.spaceId, folderTarget.prefix)
              .then((count) =>
                notify({
                  message:
                    count === 0
                      ? "All files in this folder are already private."
                      : `Switched ${count} file${count === 1 ? "" : "s"} to private.`,
                }),
              )
              .catch((reason: unknown) => notify({ message: errorText(reason), tone: "error" }));
          }}
        />
      );
    }
    const fileId = extractFileIdFromNodeId(node.id);
    if (fileId && !node.readOnly) {
      const targetFile = files.find((item) => item.id === fileId);
      if (targetFile) {
        return (
          <MenuItem
            icon={Trash2}
            label="Move to Trash"
            danger
            onSelect={() => {
              void trashFile(targetFile.id, targetFile.version).catch((reason: unknown) =>
                notify({ message: errorText(reason), tone: "error" }),
              );
            }}
          />
        );
      }
    }
    return null;
  };

  const toolbar = (
    <FramedBar
      start={
        <Text size="page" weight="semibold" tone="bright">
          Memory
        </Text>
      }
    >
      <ActionBar
        label="Memory actions"
        width="content"
        items={[
          {
            id: "refresh",
            label: "Refresh memory",
            icon: RefreshCw,
            priority: 1,
            onSelect: () => void load(resolvedSpaceId),
          },
          {
            id: "new-file",
            label: "New file",
            icon: Plus,
            priority: 2,
            variant: "primary",
            disabled: spaceSummaries.length === 0,
            onSelect: () => {
              setCreateError("");
              setNewFileOpen(true);
            },
          },
        ]}
      />
    </FramedBar>
  );

  return (
    <FramedPage toolbar={toolbar}>
      <div className="flex h-full min-h-0 flex-1 overflow-hidden">
        <SplitPanes
          direction="horizontal"
          autoSaveId="misty-memory-split"
          className="h-full min-h-0 overflow-hidden"
        >
          <SplitPane defaultSize={34} minSize={24} maxSize={52} className="h-full min-h-0">
            <div className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto p-3 misty-scrollbar-stable">
              <SearchField
                wide
                aria-label="Search memory files"
                placeholder="Search memory"
                value={searchQuery}
                onChange={(event) => void search(event.target.value)}
                onClear={() => void search("")}
              />

              {searchQuery.trim() ? (
                searching ? (
                  <PaneLoading label="Memory search" inline />
                ) : searchHits.length === 0 ? (
                  <EmptyState inline title="No matching memory files" />
                ) : (
                  <div className="grid gap-1" data-slot="memory-server-search-hits">
                    {searchHits.map((hit) => (
                      <ListRow
                        key={hit.id}
                        label={hit.path}
                        description={hit.snippet || hit.source_detail}
                        trailing={
                          <Badge
                            tone={hit.is_public ? "green" : undefined}
                            variant={hit.is_public ? undefined : "outline"}
                          >
                            {hit.is_public ? "Public" : "Private"}
                          </Badge>
                        }
                        onOpen={() => jumpToSearchHit(hit)}
                      />
                    ))}
                  </div>
                )
              ) : (
                <>
                  <DepartedFilesBanner
                    files={departedFiles}
                    spaces={spaceSummaries}
                    mutating={mutating}
                    onMove={async (file, targetSpaceId) => {
                      await moveFile(file.id, {
                        target_space_id: targetSpaceId,
                        target_path: file.path,
                        expected_version: file.version,
                      });
                    }}
                    onTrash={async (file) => {
                      await trashFile(file.id, file.version);
                    }}
                  />

                  {error ? (
                    <ErrorState
                      inline
                      title="Memory couldn't load"
                      line={error}
                      action={{ label: "Try again", onClick: () => void load(resolvedSpaceId) }}
                    />
                  ) : loading && files.length === 0 ? (
                    <PaneLoading label="Memory" inline />
                  ) : activeUiRoot ? (
                    <MemoryTree
                      root={activeUiRoot}
                      spaces={switcherSpaces}
                      activeSpaceId={resolvedSpaceId}
                      onSpaceChange={setActiveSpace}
                      zoomedNodeId={zoomedNodeId}
                      onZoomChange={setZoomedNode}
                      selectedId={selectedFileId ? `file:${selectedFileId}` : null}
                      highlightedId={highlightedNodeId}
                      renderNodeMenu={renderNodeMenu}
                      onSelect={(node) => {
                        const fileId = extractFileIdFromNodeId(node.id);
                        if (fileId) selectFile(fileId);
                      }}
                      className="min-h-48 flex-1"
                    />
                  ) : (
                    <EmptyState
                      inline
                      title="No memory files yet"
                      line="Create a private Markdown note in a Space to get started."
                      action={
                        spaceSummaries.length > 0
                          ? { label: "New file", onClick: () => setNewFileOpen(true) }
                          : undefined
                      }
                    />
                  )}

                  <MemoryTrashSection
                    trashedFiles={trashedFiles}
                    mutating={mutating}
                    onRestore={async (file) => {
                      await restoreFile(file.id, file.version);
                    }}
                    onEmptyTrash={async () => {
                      await emptyTrash();
                    }}
                  />
                </>
              )}
            </div>
          </SplitPane>

          <SplitHandle direction="horizontal" label="Resize memory sidebar" seam />

          <SplitPane defaultSize={66} minSize={40} className="h-full min-h-0 overflow-hidden">
            {selectedFile ? (
              <MemoryFileInspector
                file={selectedFile}
                spaceName={selectedSpaceName}
                spaces={spaceSummaries}
                isOwner={selectedFile.owner_user_id === currentUserId}
                isSpaceOwner={selectedSpace?.role === "owner"}
                versions={versionsByFileId[selectedFile.id] ?? []}
                versionsLoading={versionsLoadingId === selectedFile.id}
                mutating={mutating}
                onSaveContent={async (file, content) => {
                  if (!file.space_id) return;
                  await saveFile({
                    space_id: file.space_id,
                    path: file.path,
                    content,
                    expected_version: file.version,
                    origin: "you",
                  });
                }}
                onCheckFile={async (file) => {
                  await checkFile(file.id, file.version);
                }}
                onSetPublic={async (file, nextPublic) => {
                  await setPublic(file.id, nextPublic, file.version);
                }}
                onMoveFile={async (file, targetSpaceId) => {
                  await moveFile(file.id, {
                    target_space_id: targetSpaceId,
                    target_path: file.path,
                    expected_version: file.version,
                  });
                }}
                onTrashFile={async (file) => {
                  await trashFile(file.id, file.version);
                }}
                onUndoToVersion={async (file, version) => {
                  await undoToVersion(file, version);
                }}
              />
            ) : (
              <EmptyState
                title="Select a memory file"
                line="Your files stay private by default until you share them with a Space."
                action={
                  spaceSummaries.length > 0
                    ? { label: "New file", onClick: () => setNewFileOpen(true) }
                    : undefined
                }
              />
            )}
          </SplitPane>
        </SplitPanes>
      </div>

      <Dialog open={newFileOpen} onOpenChange={(open) => !mutating && setNewFileOpen(open)}>
        <DialogContent size="md">
          <DialogHeader>
            <DialogTitle>New memory file</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-4">
            <Text as="p" size="meta" tone="muted" wrap className="m-0">
              New memory files start private to you. You can organize them in nested folders like
              notes/setup.md.
            </Text>
            <Field label="File path">
              <Input
                value={newPath}
                placeholder="notes/setup.md"
                disabled={mutating}
                onChange={(event) => {
                  setNewPath(event.target.value);
                  setCreateError("");
                }}
              />
            </Field>
            <Field label="Markdown content">
              <Textarea
                value={newContent}
                placeholder="What should be remembered"
                disabled={mutating}
                onChange={(event) => setNewContent(event.target.value)}
                className="min-h-36 resize-none"
              />
            </Field>
            <FieldError message={createError} />
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={mutating} onClick={() => setNewFileOpen(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={mutating || !newPath.trim()}
              onClick={() => void createNewFile()}
            >
              Create
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </FramedPage>
  );
}
