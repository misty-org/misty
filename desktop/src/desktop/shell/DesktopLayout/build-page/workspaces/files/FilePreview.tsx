import type { beginWorkspaceReview } from "./workspaceReview";
import { useWorkspaceDisk } from "./useWorkspaceDisk";
import { WorkspaceFileConflict } from "./WorkspaceFileConflict";
import { workspaceDocuments } from "./workspaceDocuments";
import { markdownSourceLinks } from "./markdownSourceLinks";
import { workspaceSymbols } from "./workspaceSymbols";
import {
  useWorkspaceDrafts,
  type EditorOwner,
  documentKey,
  normalizedText,
  draftBytes,
  editFile,
  changeOnDisk,
  saveFile,
} from "./workspaceDrafts";
import { keepAgentEdits, undoAgentEdits } from "./agentReviews";
import { isDataset, type EditorTarget } from "./editorTabs";
import { WorkspaceFileDataset } from "./WorkspaceFileDataset";
import type { useWorkspaceTabs } from "./useWorkspaceTabs";
import { lazy, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { EditorView } from "@codemirror/view";
import {
  Badge,
  Button,
  EmptyState,
  ErrorState,
  PaneLoading,
  Spinner,
  Text,
  type DatasetViews,
  ToolSuspense,
} from "@misty-ui/desktop";
import { useAgentReview, type FileReviewActions } from "./UseAgentReview";
import { EmbeddedUniversalPreview } from "@/features/file-access";
import {
  isHtmlFile,
  isMarkdownFile,
  WorkspaceSourcePreview,
} from "@/features/agents/projectRepository";
import { workspaceAbsolutePath } from "./workspaceFilesHelpers";

const WorkspaceMarkdownDocument = lazy(() => import("./WorkspaceMarkdownDocument"));
const AUTOSAVE_PREF_KEY = "misty.files.autosave";

function readAutosavePref(): boolean {
  try {
    return window.localStorage.getItem(AUTOSAVE_PREF_KEY) !== "false";
  } catch {
    return true;
  }
}

export function FilePreview({
  owner,
  datasetViews,
  review,
  target,
  navigation,
  onSearchWorkspace,
  onOpen,
  onRead,
}: {
  owner: EditorOwner;
  datasetViews: DatasetViews;
  review?: typeof beginWorkspaceReview;
  target: EditorTarget;
  navigation: ReturnType<typeof useWorkspaceTabs>["navigation"];
  onOpen(target: EditorTarget): void;
  onSearchWorkspace(query: string): void;
  onRead(path: string): void;
}) {
  const path = target.relative;
  const [editorView, setEditorView] = useState<EditorView | null>(null);
  const [autosave, setAutosave] = useState<boolean>(readAutosavePref);
  const autosaveTimer = useRef<number | null>(null);
  const symbols = useMemo(() => workspaceSymbols(owner, path, onOpen), [owner, path, onOpen]);
  const disk = useWorkspaceDisk(owner, path, onRead);
  const { snapshot, retry, draft, external } = disk;

  const toggleAutosave = () => {
    setAutosave((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(AUTOSAVE_PREF_KEY, String(next));
      } catch {}
      return next;
    });
  };

  useEffect(() => {
    if (autosaveTimer.current !== null) {
      window.clearTimeout(autosaveTimer.current);
      autosaveTimer.current = null;
    }
    if (
      !autosave ||
      !disk.visible ||
      external ||
      !draft ||
      draft.saving ||
      draft.error ||
      snapshot?.url ||
      snapshot?.file.truncated
    ) {
      return;
    }
    const textNow = draft.text;
    const savedNow = normalizedText(draft.original);
    if (textNow === savedNow) return;
    autosaveTimer.current = window.setTimeout(() => {
      void saveFile(owner, path);
    }, 800);
    return () => {
      if (autosaveTimer.current !== null) {
        window.clearTimeout(autosaveTimer.current);
        autosaveTimer.current = null;
      }
    };
  }, [
    autosave,
    disk.visible,
    draft,
    external,
    owner,
    path,
    snapshot?.file.truncated,
    snapshot?.url,
  ]);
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
  const reviewActions = useMemo<FileReviewActions>(
    () => ({
      undo: (before, after) => changeOnDisk(owner, path, before, after),
      undoAll: () => undoAgentEdits(owner, path),
      keepAll: () => keepAgentEdits(owner, path),
    }),
    [owner, path],
  );
  const agentReview = useAgentReview({
    view: editorView,
    reviewPath: workspaceAbsolutePath(owner, path),
    name: path.split("/").pop() ?? path,
    readOnly: fileText === null || truncated,
    actions: reviewActions,
  });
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
  const isDirty = Boolean(draft && draft.text !== normalizedText(draft.original));
  const autosaveStatusBar = !snapshot.file.truncated ? (
    <div className="flex items-center justify-between gap-2 border-b border-[var(--workbench-divider)] bg-row-hover/40 px-3 py-1">
      <div className="flex min-w-0 items-center gap-2">
        {external ? (
          <Badge tone="amber">Conflict on disk</Badge>
        ) : draft?.error ? (
          <Badge tone="red">Save failed</Badge>
        ) : draft?.saving ? (
          <Spinner size="sm" label="Saving" />
        ) : isDirty && !autosave ? (
          <Badge tone="amber">Unsaved changes</Badge>
        ) : null}
        {draft?.error ? (
          <Text size="caption" tone="danger" full>
            {draft.error}
          </Text>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {isDirty && !draft?.saving && !external ? (
          <Button variant="quiet" size="sm" onClick={() => void saveFile(owner, path)}>
            Save now
          </Button>
        ) : null}
        <Button variant="quiet" size="sm" onClick={toggleAutosave}>
          {autosave ? "Autosave: On" : "Autosave: Off"}
        </Button>
      </div>
    </div>
  ) : null;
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
          extraExtensions: agentReview.extensions,
          topSlot: (
            <>
              {autosaveStatusBar}
              {agentReview.bar}
            </>
          ),
          onEditorView: setEditorView,
        }}
      />
    </ToolSuspense>
  );
  return (
    <>
      <WorkspaceFileConflict owner={owner} path={path} disk={disk} />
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
