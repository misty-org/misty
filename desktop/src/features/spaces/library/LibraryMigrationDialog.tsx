import { useEffect, useRef, useState } from "react";
import { FileText, Upload } from "lucide-react";
import { csvToRows, markdownToRows, newNote } from "@features/spaces/note/noteEditor";
import {
  Badge,
  Button,
  Checkbox,
  FieldError,
  FileInput,
  MigrationDialog,
  PaneLoading,
  RowGroup,
  RowItem,
  Surface,
  Text,
  notify,
  type MigrationSourceItem,
} from "@misty-ui/desktop";
import {
  closeMigrationModal,
  markMigrationBatchUndone,
  recordMigrationBatch,
  registerMigrationUndoHandler,
  useMigrationModalStore,
} from "@features/account/migrations";
import { spaceNavigationName, useWindowSpace } from "@features/spaces";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import { saveNote } from "@features/spaces/note/noteCodec";
import { roomKinds } from "@features/spaces/rooms/roomKinds";
import { errorText } from "@shared/lib/format";
import {
  parseNotionZipExport,
  prepareLocalLibraryFiles,
  type PreparedLibraryNode,
} from "./libraryMigration";

type LibrarySourceId = "obsidian" | "notion" | "local-files";

const LIBRARY_SOURCES: readonly MigrationSourceItem[] = [
  {
    id: "obsidian",
    title: "Obsidian vault",
    subtitle: "Preserve folder hierarchy, rewrite [[wikilinks]], and upload attachments",
    mark: "obsidian",
  },
  {
    id: "notion",
    title: "Notion export (.zip)",
    subtitle: "Strip UUID suffixes, convert notes and CSV tables into Misty Library items",
    mark: "notion",
  },
  {
    id: "local-files",
    title: "Markdown & Office files",
    subtitle: "Import local .md, .txt, .html, .csv, .docx, .xlsx, or .pptx files",
    icon: <FileText aria-hidden="true" />,
  },
];

export function LibraryMigrationDialog() {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const initialSourceId = useMigrationModalStore((state) => state.initialSourceId);
  const open = openSurface === "library";
  const space = useWindowSpace();

  const fileRef = useRef<HTMLInputElement | null>(null);
  const folderRef = useRef<HTMLInputElement | null>(null);

  const [source, setSource] = useState<LibrarySourceId | null>(null);
  const [nodes, setNodes] = useState<PreparedLibraryNode[]>([]);
  const [selectedIdx, setSelectedIdx] = useState<Set<number>>(() => new Set());
  const [shared, setShared] = useState(true);
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [createdIds, setCreatedIds] = useState<string[]>([]);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);

  useEffect(() => {
    return registerMigrationUndoHandler("library", async (batch) => {
      const targetSpace = batch.spaceId || space?.id;
      const ids = Array.isArray(batch.meta?.artifactIds)
        ? (batch.meta.artifactIds as string[])
        : [];
      if (!targetSpace) return;
      for (const id of ids.reverse()) {
        await artifactsAPI.remove(targetSpace, id).catch(() => {});
      }
    });
  }, [space?.id]);

  useEffect(() => {
    if (!open) {
      setSource(null);
      setNodes([]);
      setSelectedIdx(new Set());
      setError(null);
      setCreatedIds([]);
      setLastBatchId(null);
      return;
    }
    if (
      initialSourceId === "obsidian" ||
      initialSourceId === "notion" ||
      initialSourceId === "local-files"
    ) {
      setSource(initialSourceId);
    }
  }, [initialSourceId, open]);

  const applyNodes = (list: PreparedLibraryNode[]) => {
    setNodes(list);
    setSelectedIdx(new Set(list.map((_, i) => i)));
  };

  const handleNotionZip = async (file: File | undefined) => {
    if (!file) return;
    setLoading(true);
    setError(null);
    try {
      const parsed = await parseNotionZipExport(await file.arrayBuffer());
      applyNodes(parsed);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  };

  const handleLocalFiles = async (fileList: FileList | null, isObsidian: boolean) => {
    if (!fileList || fileList.length === 0) return;
    setLoading(true);
    setError(null);
    try {
      const entries = Array.from(fileList).map((file) => ({
        file,
        relativePath:
          (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name,
      }));
      const prepared = await prepareLocalLibraryFiles(entries, isObsidian);
      applyNodes(prepared);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  };

  const handleImport = async () => {
    if (!space || selectedIdx.size === 0 || !source) return;
    setImporting(true);
    setError(null);
    const chosen = nodes.filter((_, i) => selectedIdx.has(i));
    const batchId = `lib_${crypto.randomUUID()}`;
    const created: string[] = [];
    const folderIds = new Map<string, string>();

    const ensureFolder = async (parts: string[]): Promise<string | undefined> => {
      let parentId: string | undefined;
      let prefix = "";
      for (const seg of parts) {
        prefix = prefix ? `${prefix}/${seg}` : seg;
        const cached = folderIds.get(prefix);
        if (cached) {
          parentId = cached;
          continue;
        }
        const doc = newNote(seg, []);
        const blob = new Blob([saveNote(doc)], { type: roomKinds.page.mime });
        doc.destroy();
        const folderArt = await artifactsAPI.create(space.id, `${seg}.notebook`, blob, {
          mime: roomKinds.page.mime,
          place: parentId
            ? { parent_artifact_id: parentId, notebook: true }
            : { shared, notebook: true },
        });
        created.push(folderArt.id);
        announceArtifact(folderArt);
        folderIds.set(prefix, folderArt.id);
        parentId = folderArt.id;
      }
      return parentId;
    };

    try {
      for (const node of chosen) {
        const parentId = await ensureFolder(node.folderParts);
        const place = parentId ? { parent_artifact_id: parentId } : { shared };

        if (node.kind === "note" && node.markdown !== undefined) {
          const rows = await markdownToRows(node.markdown);
          const doc = newNote(node.title, rows);
          const blob = new Blob([saveNote(doc)], { type: roomKinds.page.mime });
          doc.destroy();
          const createdArt = await artifactsAPI.create(
            space.id,
            `${node.title}.${roomKinds.page.extension}`,
            blob,
            { mime: roomKinds.page.mime, place },
          );
          created.push(createdArt.id);
          announceArtifact(createdArt);
        } else if (node.kind === "sheet" && node.csvText !== undefined) {
          const rows = csvToRows(node.csvText);
          const doc = newNote(node.title, rows);
          const blob = new Blob([saveNote(doc)], { type: roomKinds.page.mime });
          doc.destroy();
          const createdArt = await artifactsAPI.create(
            space.id,
            `${node.title}.${roomKinds.page.extension}`,
            blob,
            { mime: roomKinds.page.mime, place },
          );
          created.push(createdArt.id);
          announceArtifact(createdArt);
        } else if (node.blob) {
          const createdArt = await artifactsAPI.create(
            space.id,
            `${node.title}.${node.extension || "bin"}`,
            node.blob,
            { mime: node.mime, place },
          );
          created.push(createdArt.id);
          announceArtifact(createdArt);
        }
      }

      setCreatedIds(created);
      setLastBatchId(batchId);
      recordMigrationBatch({
        id: batchId,
        surface: "library",
        source,
        label: `${created.length} Library item${created.length === 1 ? "" : "s"} in ${spaceNavigationName(space)}`,
        itemCount: created.length,
        spaceId: space.id,
        meta: { artifactIds: created },
      });
      notify({
        message: `Imported ${created.length} item${created.length === 1 ? "" : "s"} into Library.`,
      });
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setImporting(false);
    }
  };

  const handleUndo = async () => {
    if (!space || !lastBatchId || createdIds.length === 0) return;
    setImporting(true);
    try {
      for (const id of [...createdIds].reverse()) {
        await artifactsAPI.remove(space.id, id).catch(() => {});
      }
      markMigrationBatchUndone(lastBatchId);
      setCreatedIds([]);
      setLastBatchId(null);
      notify({ message: "Library import undone." });
    } finally {
      setImporting(false);
    }
  };

  return (
    <MigrationDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) closeMigrationModal();
      }}
      size="lg"
      title="Import to Library"
      description="Import notes, notebooks, tables, and Office documents into this Space's Library."
      sources={LIBRARY_SOURCES}
      selectedSourceId={source}
      onSelectSource={(next) => {
        setSource(next as LibrarySourceId | null);
        setNodes([]);
        setSelectedIdx(new Set());
        setError(null);
        setLastBatchId(null);
      }}
      busy={loading || importing}
      confirmLabel={`Import ${selectedIdx.size || ""} item${selectedIdx.size === 1 ? "" : "s"}`.trim()}
      confirmDisabled={!space || selectedIdx.size === 0 || Boolean(lastBatchId)}
      hideConfirm={Boolean(lastBatchId)}
      onConfirm={() => void handleImport()}
      onUndo={lastBatchId ? () => void handleUndo() : undefined}
    >
      <div className="grid gap-3">
        {space ? (
          <Surface
            tone="faint"
            radius="md"
            className="flex items-center justify-between gap-2 p-2.5"
          >
            <Text size="meta" tone="muted">
              Target Space: {spaceNavigationName(space)}
            </Text>
            <label className="flex items-center gap-2">
              <Checkbox checked={shared} onCheckedChange={(v) => setShared(Boolean(v))} />
              <Text size="meta">Share with Space</Text>
            </label>
          </Surface>
        ) : (
          <FieldError message="Switch to a Space before importing into Library." />
        )}

        <FileInput
          ref={fileRef}
          multiple={source === "local-files"}
          accept={
            source === "notion"
              ? ".zip,application/zip"
              : ".md,.markdown,.txt,.html,.htm,.csv,.tsv,.docx,.xlsx,.pptx,.png,.jpg,.jpeg,.pdf"
          }
          onChange={(e) => {
            if (source === "notion") {
              void handleNotionZip(e.target.files?.[0]);
            } else {
              void handleLocalFiles(e.target.files, false);
            }
            e.target.value = "";
          }}
        />
        <FileInput
          ref={folderRef}
          // @ts-expect-error webkitdirectory is standard in Chromium/CEF
          webkitdirectory=""
          multiple
          onChange={(e) => {
            void handleLocalFiles(e.target.files, source === "obsidian");
            e.target.value = "";
          }}
        />

        <div className="flex items-center gap-2">
          {source === "obsidian" ? (
            <Button variant="secondary" icon={Upload} onClick={() => folderRef.current?.click()}>
              Choose Obsidian vault folder
            </Button>
          ) : source === "notion" ? (
            <Button variant="secondary" icon={Upload} onClick={() => fileRef.current?.click()}>
              Choose Notion .zip export
            </Button>
          ) : (
            <>
              <Button variant="secondary" icon={Upload} onClick={() => fileRef.current?.click()}>
                Choose files
              </Button>
              <Button variant="quiet" onClick={() => folderRef.current?.click()}>
                Choose folder
              </Button>
            </>
          )}
        </div>

        {error ? <FieldError message={error} /> : null}
        {loading ? <PaneLoading label="Reading export" inline /> : null}

        {lastBatchId ? (
          <Surface tone="faint" radius="md" className="p-3">
            <Text size="meta" tone="bright">
              Imported {createdIds.length} item{createdIds.length === 1 ? "" : "s"} into Library.
            </Text>
          </Surface>
        ) : nodes.length > 0 ? (
          <div className="grid gap-2">
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={selectedIdx.size === nodes.length}
                  onCheckedChange={(checked) =>
                    setSelectedIdx(checked ? new Set(nodes.map((_, i) => i)) : new Set())
                  }
                />
                <Text size="meta" tone="muted">
                  Select all ({nodes.length})
                </Text>
              </label>
              <Text size="meta" tone="muted">
                {selectedIdx.size} selected
              </Text>
            </div>
            <RowGroup>
              {nodes.slice(0, 100).map((node, idx) => (
                <RowItem key={`${node.relativePath}:${idx}`} multiline hover="row">
                  <Checkbox
                    checked={selectedIdx.has(idx)}
                    aria-label={`Select ${node.title}`}
                    onCheckedChange={() =>
                      setSelectedIdx((prev) => {
                        const next = new Set(prev);
                        if (next.has(idx)) next.delete(idx);
                        else next.add(idx);
                        return next;
                      })
                    }
                  />
                  <div className="grid min-w-0 flex-1 gap-0.5">
                    <div className="flex items-center gap-1.5">
                      <Text size="control" weight="medium" tone="bright" className="min-w-0">
                        {node.title}
                      </Text>
                      <Badge>{node.kind}</Badge>
                    </div>
                    <Text size="caption" tone="muted">
                      {node.folderParts.length ? node.folderParts.join(" / ") : "Root"}
                    </Text>
                  </div>
                </RowItem>
              ))}
            </RowGroup>
          </div>
        ) : null}
      </div>
    </MigrationDialog>
  );
}
