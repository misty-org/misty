import type { beginWorkspaceReview } from "./workspace_review";
import { useWorkspaceDisk } from "./use_workspace_disk";
import { WorkspaceFileConflict } from "./WorkspaceFileConflict";
import { workspaceDocuments } from "./workspace_documents";
import { markdownSourceLinks } from "./markdown_source_links";
import { workspaceSymbols } from "./workspace_symbols";
import {
  useWorkspaceDrafts,
  type EditorOwner,
  documentKey,
  normalizedText,
  draftBytes,
  editFile,
  changeOnDisk,
  onFileSaved,
  saveFile,
} from "./workspace_drafts";
import { keepAgentEdits, undoAgentEdits } from "./agent_reviews";
import { isDataset, type EditorTarget } from "./editor_tabs";
import { WorkspaceFileDataset } from "./WorkspaceFileDataset";
import type { useWorkspaceTabs } from "./use_workspace_tabs";
import { lazy, useCallback, useEffect, useLayoutEffect, useMemo, useState } from "react";
import type { EditorView } from "@codemirror/view";
import { EmptyState, ErrorState, PaneLoading, type DatasetViews, ToolSuspense } from "@misty/ui";
import {
  useEditorCodeAi,
  useEditorCodeLsp,
  useEditorFileGit,
  type CodeFileEdit,
  type EditorInlineFallbackRequest,
  type EditorReviewActions,
  type EditorSelectionContext,
  type ProjectAccessClient,
  type ProjectTarget,
} from "@/features/editor";
import { EmbeddedUniversalPreview } from "@/features/files";
import {
  isHtmlFile,
  isMarkdownFile,
  WorkspaceSourcePreview,
} from "@/features/agents/project_repository";
import { applyWorkspaceEdits } from "./workspace_edits";
import { workspaceAbsolutePath } from "./workspace_files";

const WorkspaceMarkdownDocument = lazy(() => import("./WorkspaceMarkdownDocument"));

export function FilePreview({
  owner,
  datasetViews,
  review,
  target,
  navigation,
  onSearchWorkspace,
  onOpen,
  onRead,
  onAskSelection,
  onInlineEditFallback,
  projectTarget,
  projectAccess,
  onOpenCommit,
}: {
  owner: EditorOwner;
  datasetViews: DatasetViews;
  review?: typeof beginWorkspaceReview;
  target: EditorTarget;
  navigation: ReturnType<typeof useWorkspaceTabs>["navigation"];
  onOpen(target: EditorTarget): void;
  onSearchWorkspace(query: string): void;
  onRead(path: string): void;
  onAskSelection?(selection: EditorSelectionContext): void;
  onInlineEditFallback?(request: EditorInlineFallbackRequest): void;
  projectTarget?: ProjectTarget;
  projectAccess?: ProjectAccessClient;
  onOpenCommit?(sha: string): void;
}) {
  const path = target.relative;
  const [editorView, setEditorView] = useState<EditorView | null>(null);
  const symbols = useMemo(() => workspaceSymbols(owner, path, onOpen), [owner, path, onOpen]);
  const disk = useWorkspaceDisk(owner, path, onRead);
  const { snapshot, retry, draft, external } = disk;
  const documents = useMemo(() => {
    if (!isMarkdownFile(path) || !disk.visible || snapshot?.blocked) return;
    const links = workspaceDocuments(symbols, onOpen);
    return { links, source: markdownSourceLinks(links) };
  }, [path, disk.visible, snapshot?.blocked, symbols, onOpen]);
  useLayoutEffect(() => documents?.links.mount(), [documents]);

  const fileText =
    snapshot && !snapshot.url && snapshot.file.kind === "text" && snapshot.file.text !== null
      ? snapshot.file.text
      : null;
  const truncated = snapshot?.file.truncated ?? true;
  const reviewActions = useMemo<EditorReviewActions>(
    () => ({
      undo: (before, after) => changeOnDisk(owner, path, before, after),
      undoAll: () => undoAgentEdits(owner, path),
      keepAll: () => keepAgentEdits(owner, path),
    }),
    [owner, path],
  );
  const ai = useEditorCodeAi({
    view: editorView,
    reviewPath: workspaceAbsolutePath(owner, path),
    relative: path,
    workspaceRoot: owner.root,
    readOnly: fileText === null || truncated,
    review: reviewActions,
    onAskSelection,
    onInlineEditFallback,
  });
  const handleLspOpenFile = useCallback(
    (loc: { relative: string; line?: number; column?: number }) => {
      onOpen({ relative: loc.relative, line: loc.line, column: loc.column });
    },
    [onOpen],
  );
  const onApplyEdits = useCallback(
    (files: CodeFileEdit[], name: string) => applyWorkspaceEdits(owner, files, name),
    [owner],
  );
  const lsp = useEditorCodeLsp({
    target: projectTarget,
    relative: path,
    readOnly: fileText === null || truncated,
    view: editorView,
    viewKey: documentKey(owner, ""),
    onOpenFile: handleLspOpenFile,
    onApplyEdits,
  });
  const { saved } = lsp;
  useEffect(() => onFileSaved(owner, path, () => saved()), [owner, path, saved]);
  const fileGit = useEditorFileGit({
    access: projectAccess,
    relative: path,
    readOnly: fileText === null || truncated,
    view: editorView,
    onOpenCommit,
  });
  const combinedExtensions = useMemo(
    () => [...ai.extensions, ...lsp.extensions, ...fileGit.extensions],
    [ai.extensions, fileGit.extensions, lsp.extensions],
  );
  const combinedTopSlot =
    lsp.banner || ai.topSlot || fileGit.topSlot ? (
      <div className="flex shrink-0 flex-col">
        {lsp.banner}
        {fileGit.topSlot}
        {ai.topSlot}
      </div>
    ) : null;
  const combinedHeaderExtra =
    fileGit.headerExtra || lsp.headerExtra || ai.headerExtra ? (
      <div className="flex items-center gap-0.5">
        {lsp.headerExtra}
        {fileGit.headerExtra}
        {ai.headerExtra}
      </div>
    ) : null;
  if (snapshot === undefined) return <PaneLoading label="Read file" />;
  if (!snapshot)
    return (
      <ErrorState
        title="Couldn’t open this file"
        line="Check that the file still exists in this linked workspace."
        action={{ label: "Try again", onClick: retry }}
      />
    );
  if (snapshot.url) {
    const fileName = path.split("/").pop() ?? path;
    return (
      <div className="relative flex min-h-0 min-w-0 flex-1 items-center justify-center overflow-auto p-3">
        <EmbeddedUniversalPreview
          key={`${path}:${snapshot.url}`}
          name={fileName}
          mimeType={snapshot.mime ?? ""}
          url={snapshot.url}
        />
      </div>
    );
  }
  if (snapshot.file.kind !== "text" || snapshot.file.text === null)
    return (
      <EmptyState
        title="Binary file"
        line={"This file contains " + snapshot.file.size.toLocaleString() + " bytes."}
      />
    );
  const original = draft?.original ?? snapshot.file.text;
  const text = draft?.text ?? normalizedText(original);
  const source = (
    <ToolSuspense label="Read source" what="this file">
      <WorkspaceSourcePreview
        path={workspaceAbsolutePath(owner, path)}
        content={snapshot.file}
        binding={{
          relative: path,
          onSearchWorkspace,
          beginReview:
            review && disk.visible && !external && !draft?.saving && !snapshot.file.truncated
              ? () => review(owner, path, original, snapshot.file.revision, text)
              : undefined,
          html:
            isHtmlFile(path) && !snapshot.file.truncated && !snapshot.blocked
              ? {
                  shown: !!target.preview,
                  active: disk.visible,
                  onShow: (preview) => onOpen({ relative: path, preview }),
                }
              : undefined,
          markdown: isMarkdownFile(path)
            ? {
                shown: !!target.preview,
                onShow: (preview) => onOpen({ relative: path, preview }),
                documents: documents?.source,
                render: (text) => (
                  <WorkspaceMarkdownDocument
                    path={path}
                    text={text}
                    onOpen={onOpen}
                    onDocument={documents?.links.open}
                  />
                ),
              }
            : undefined,
          text,
          saved: normalizedText(original),
          saving: !!draft?.saving || external,
          error: draft?.error,
          navigation,
          symbols,
          line: target.line,
          column: target.column,
          onChange: (text) => {
            if (!snapshot.file.truncated) editFile(owner, path, original, text);
          },
          onSave: async () => {
            if (!external) await saveFile(owner, path);
          },
          extraExtensions: combinedExtensions,
          topSlot: combinedTopSlot,
          headerExtra: combinedHeaderExtra,
          onEditorView: setEditorView,
        }}
      />
    </ToolSuspense>
  );
  return (
    <>
      <WorkspaceFileConflict owner={owner} path={path} disk={disk} />
      {fileGit.dialogs}
      {lsp.dialogs}
      {isDataset(path) ? (
        <WorkspaceFileDataset
          owner={owner}
          file={snapshot.file}
          onReload={retry}
          path={path}
          views={datasetViews}
          source={source}
          table={target.preview !== false}
          content={draft ? draftBytes(draft) : original}
          dirty={!!draft}
          saving={!!draft?.saving}
          active={disk.visible}
          error={draft?.error}
          onTableChange={(preview) => onOpen({ relative: path, preview })}
          onChange={(next) => {
            const current = useWorkspaceDrafts.getState().drafts.get(documentKey(owner, path));
            if (snapshot.file.truncated || !disk.visible || current !== draft) return false;
            editFile(owner, path, original, normalizedText(next), next);
            return true;
          }}
          onSave={
            external
              ? undefined
              : async () => {
                  const current = useWorkspaceDrafts
                    .getState()
                    .drafts.get(documentKey(owner, path));
                  if (disk.visible && current === draft) await saveFile(owner, path);
                }
          }
        />
      ) : (
        source
      )}
    </>
  );
}
