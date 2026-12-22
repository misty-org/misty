import { useEffect, useMemo, useState } from "react";
import { Download, FileText, Folder, Globe, Lock, Pencil, Plus, Trash2 } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  Input,
  PaneLoading,
  RowTools,
  Separator,
  Text,
  Textarea,
  TreeRow,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { memoryAPI, type ChannelMemoryFile } from "./memory_api";
import {
  importWorkspaceMarkdownToPrivateMemory,
  memoryV2API,
  type OwnerMemoryItem,
  type SpaceMemoryPublication,
} from "./memory_v2_api";

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

export type MemoryVisibilityChoice = "private" | "space";

export interface MemoryModalProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  spaceId: string;
  channelId: string;
  channelName?: string;
  spaceName?: string;
  workspaceId?: string;
  workspaceFolder?: string;
}

type Selection =
  | { kind: "file"; key: string }
  | { kind: "publication"; id: string }
  | { kind: "private"; id: string }
  | { kind: "compose" }
  | null;

function formatUpdatedTime(iso: string): string {
  const parsed = Date.parse(iso);
  if (Number.isNaN(parsed)) return "Updated";
  const seconds = Math.max(0, Math.floor((Date.now() - parsed) / 1000));
  if (seconds < 60) return "Updated just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `Updated ${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `Updated ${hours}h ago`;
  const days = Math.floor(hours / 24);
  return `Updated ${days}d ago`;
}

function contributorLabel(file: ChannelMemoryFile): string {
  const person = file.updated_by_name?.trim();
  const agent = file.updated_by_agent?.trim();
  if (person && agent) return `${person} & ${agent}`;
  if (person) return person;
  if (agent) return agent;
  return "Space member";
}

function normalizeHandle(raw: string | undefined): string {
  const cleaned = (raw ?? "")
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return cleaned.slice(0, 32) || "me";
}

function ensureMdName(raw: string): string {
  const trimmed = raw.trim().replace(/^\/+|\/+$/g, "");
  if (!trimmed) return "";
  return trimmed.endsWith(".md") ? trimmed : `${trimmed}.md`;
}

function fileKey(file: Pick<ChannelMemoryFile, "owner_handle" | "name">): string {
  return `${file.owner_handle}/${file.name}`;
}

function encodeUTF8Base64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (const b of bytes) {
    binary += String.fromCharCode(b);
  }
  return btoa(binary);
}

export function MemoryModal({
  open,
  onOpenChange,
  spaceId,
  channelId,
  channelName,
  spaceName,
  workspaceId,
  workspaceFolder,
}: MemoryModalProps) {
  const me = useUserStore((state) => state.me);
  const myHandle = useMemo(() => normalizeHandle(me?.username), [me?.username]);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const [files, setFiles] = useState<ChannelMemoryFile[]>([]);
  const [publications, setPublications] = useState<SpaceMemoryPublication[]>([]);
  const [privateItems, setPrivateItems] = useState<OwnerMemoryItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [selection, setSelection] = useState<Selection>(null);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [importing, setImporting] = useState(false);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [creatingFile, setCreatingFile] = useState(false);
  const [newScope, setNewScope] = useState<"space" | "user">("user");
  const [newName, setNewName] = useState("");

  // Memory v2 composer state (two visibility choices: Private default, Space with preview).
  const [composeVisibility, setComposeVisibility] = useState<MemoryVisibilityChoice>("private");
  const [composeTitle, setComposeTitle] = useState("");
  const [composeBody, setComposeBody] = useState("");

  // Space publication correction (supersession) state.
  const [correctingId, setCorrectingId] = useState<string | null>(null);
  const [correctTitle, setCorrectTitle] = useState("");
  const [correctBody, setCorrectBody] = useState("");

  const destinationSpaceLabel = spaceName?.trim() || channelName?.trim() || spaceId;

  useEffect(() => {
    if (!open || !spaceId || !channelId) return;
    let active = true;
    setLoading(true);
    setError(null);
    void Promise.all([
      memoryAPI.list(spaceId, channelId),
      memoryV2API.listSpacePublications(spaceId).catch(() => [] as SpaceMemoryPublication[]),
      memoryV2API.listPrivateMemory().catch(() => [] as OwnerMemoryItem[]),
    ])
      .then(([loadedFiles, loadedPubs, loadedPrivate]) => {
        if (!active) return;
        setFiles(loadedFiles);
        setPublications(loadedPubs);
        setPrivateItems(loadedPrivate);
        setSelection((prev) => {
          if (prev?.kind === "compose") return prev;
          if (prev?.kind === "file" && loadedFiles.some((f) => fileKey(f) === prev.key)) return prev;
          if (prev?.kind === "publication" && loadedPubs.some((p) => p.id === prev.id)) return prev;
          if (prev?.kind === "private" && loadedPrivate.some((m) => m.id === prev.id)) return prev;
          if (loadedFiles.length > 0) return { kind: "file", key: fileKey(loadedFiles[0]) };
          if (loadedPubs.length > 0) return { kind: "publication", id: loadedPubs[0].id };
          if (loadedPrivate.length > 0) return { kind: "private", id: loadedPrivate[0].id };
          return null;
        });
      })
      .catch((err: unknown) => {
        if (!active) return;
        setError(errorText(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open, spaceId, channelId, attempt]);

  const selectedFile = useMemo(
    () =>
      selection?.kind === "file"
        ? (files.find((item) => fileKey(item) === selection.key) ?? null)
        : null,
    [files, selection],
  );
  const selectedPublication = useMemo(
    () =>
      selection?.kind === "publication"
        ? (publications.find((item) => item.id === selection.id) ?? null)
        : null,
    [publications, selection],
  );
  const selectedPrivate = useMemo(
    () =>
      selection?.kind === "private"
        ? (privateItems.find((item) => item.id === selection.id) ?? null)
        : null,
    [privateItems, selection],
  );

  const selectedContent = selectedFile?.content ?? "";
  useEffect(() => {
    setDraft(selectedContent);
  }, [selectedFile?.id, selectedFile?.version, selectedContent]);

  const { spaceFiles, userFolders } = useMemo(() => {
    const root: ChannelMemoryFile[] = [];
    const grouped = new Map<string, ChannelMemoryFile[]>();
    for (const file of files) {
      if (!file.owner_handle) {
        root.push(file);
      } else {
        const list = grouped.get(file.owner_handle) ?? [];
        list.push(file);
        grouped.set(file.owner_handle, list);
      }
    }
    root.sort((a, b) => a.name.localeCompare(b.name));
    const folders = [...grouped.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([handle, items]) => ({
        handle,
        files: [...items].sort((a, b) => a.name.localeCompare(b.name)),
      }));
    return { spaceFiles: root, userFolders: folders };
  }, [files]);

  const dirty = selectedFile !== null && draft !== selectedFile.content;

  const handleSaveFile = async () => {
    if (!selectedFile || !dirty || saving) return;
    setSaving(true);
    try {
      const updated = await memoryAPI.put(spaceId, channelId, {
        owner_handle: selectedFile.owner_handle,
        name: selectedFile.name,
        content: draft,
        expected_version: selectedFile.version,
      });
      setFiles((prev) => prev.map((f) => (fileKey(f) === fileKey(updated) ? updated : f)));
      setDraft(updated.content);
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleCreateFile = async () => {
    const fileName = ensureMdName(newName);
    if (!fileName || saving) return;
    const ownerHandle = newScope === "space" ? "" : myHandle;
    setSaving(true);
    try {
      const created = await memoryAPI.put(spaceId, channelId, {
        owner_handle: ownerHandle,
        name: fileName,
        content: `# ${fileName.replace(/\.md$/i, "")}\n\n`,
      });
      setFiles((prev) => {
        const key = fileKey(created);
        return [...prev.filter((f) => fileKey(f) !== key), created];
      });
      setSelection({ kind: "file", key: fileKey(created) });
      setDraft(created.content);
      setNewName("");
      setCreatingFile(false);
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteFile = (file: ChannelMemoryFile) => {
    void confirm({
      title: `Delete ${file.name}?`,
      what: `This removes ${file.path} for everyone in this Space. This can't be undone.`,
      onConfirm: async () => {
        await memoryAPI.remove(spaceId, channelId, file.owner_handle, file.name);
        setFiles((prev) => {
          const next = prev.filter((item) => fileKey(item) !== fileKey(file));
          if (selection?.kind === "file" && selection.key === fileKey(file)) {
            setSelection(next[0] ? { kind: "file", key: fileKey(next[0]) } : null);
          }
          return next;
        });
      },
    });
  };

  const openComposer = () => {
    setComposeVisibility("private");
    setComposeTitle("");
    setComposeBody("");
    setCorrectingId(null);
    setSelection({ kind: "compose" });
  };

  const handleSubmitMemory = async () => {
    const title = composeTitle.trim();
    const body = composeBody.trim();
    if (!title || !body || saving) return;
    setSaving(true);
    try {
      if (composeVisibility === "private") {
        const id = `mem_${Date.now()}`;
        const blob = await memoryV2API.putEncryptedBlob({
          id: `blob_${id}`,
          kind: "memory",
          object_id: id,
          expected_revision: 0,
          aad_metadata: { schema: "memory.v2", visibility: "private" },
          ciphertext: encodeUTF8Base64(JSON.stringify({ title, body })),
          wrapped_keys_json: { local: "client-managed" },
        });
        const created = await memoryV2API.createPrivateMemory({
          blob_id: blob.id,
          source_ref: `manual:${title.toLowerCase().replace(/\s+/g, "-")}`,
        });
        setPrivateItems((prev) => [created, ...prev.filter((item) => item.id !== created.id)]);
        setSelection({ kind: "private", id: created.id });
        notify({ message: "Saved to private memory." });
      } else {
        const published = await memoryV2API.publishSpaceMemory(spaceId, {
          title,
          body,
        });
        setPublications((prev) => [published, ...prev]);
        setSelection({ kind: "publication", id: published.id });
        notify({ message: `Published to ${destinationSpaceLabel}.` });
      }
      setComposeTitle("");
      setComposeBody("");
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleStartCorrection = (pub: SpaceMemoryPublication) => {
    setCorrectingId(pub.id);
    setCorrectTitle(pub.title);
    setCorrectBody(pub.body);
  };

  const handleSaveCorrection = async (pub: SpaceMemoryPublication) => {
    const nextTitle = correctTitle.trim();
    const nextBody = correctBody.trim();
    if (!nextTitle || !nextBody || saving) return;
    setSaving(true);
    try {
      const superseded = await memoryV2API.correctSpaceMemory(spaceId, pub.id, {
        title: nextTitle,
        body: nextBody,
        supersede: true,
        expected_revision: pub.revision,
      });
      setPublications((prev) => [superseded, ...prev.filter((item) => item.id !== pub.id)]);
      setSelection({ kind: "publication", id: superseded.id });
      setCorrectingId(null);
      notify({ message: "Published corrected Space memory." });
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleWithdrawPublication = (pub: SpaceMemoryPublication) => {
    void confirm({
      title: `Withdraw "${pub.title}"?`,
      what: `This removes the published memory from ${destinationSpaceLabel} immediately. Previously read copies cannot be recalled.`,
      onConfirm: async () => {
        await memoryV2API.withdrawSpaceMemory(spaceId, pub.id);
        setPublications((prev) => {
          const next = prev.filter((item) => item.id !== pub.id);
          if (selection?.kind === "publication" && selection.id === pub.id) {
            setSelection(next[0] ? { kind: "publication", id: next[0].id } : null);
          }
          return next;
        });
      },
    });
  };

  const handleDeletePrivate = (item: OwnerMemoryItem) => {
    void confirm({
      title: "Delete private memory?",
      what: "This removes the encrypted memory reference from your private memory.",
      onConfirm: async () => {
        await memoryV2API.deletePrivateMemory(item.id);
        setPrivateItems((prev) => {
          const next = prev.filter((m) => m.id !== item.id);
          if (selection?.kind === "private" && selection.id === item.id) {
            setSelection(next[0] ? { kind: "private", id: next[0].id } : null);
          }
          return next;
        });
      },
    });
  };

  const handleImportWorkspaceMarkdown = async () => {
    if (!workspaceId || !workspaceFolder || importing) return;
    setImporting(true);
    try {
      const result = await importWorkspaceMarkdownToPrivateMemory({
        workspaceId,
        workspaceFolder,
      });
      if (result.items.length > 0) {
        setPrivateItems((prev) => {
          const byId = new Map(prev.map((item) => [item.id, item]));
          for (const item of result.items) byId.set(item.id, item);
          return [...byId.values()];
        });
      }
      notify({
        message: `Imported ${result.imported} private ${result.imported === 1 ? "memory" : "memories"} (${result.skipped} unchanged). Original Markdown files left untouched.`,
      });
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setImporting(false);
    }
  };

  const renderFileRow = (file: ChannelMemoryFile, depth: number) => (
    <TreeRow
      key={fileKey(file)}
      label={file.name}
      depth={depth}
      icon={<FileText />}
      selected={selection?.kind === "file" && selection.key === fileKey(file)}
      onOpen={() => {
        setCorrectingId(null);
        setSelection({ kind: "file", key: fileKey(file) });
      }}
      end={
        <RowTools reveal="hover">
          <IconButton label={`Delete ${file.name}`} onClick={() => handleDeleteFile(file)}>
            <Trash2 />
          </IconButton>
        </RowTools>
      }
    />
  );

  let list;
  if (loading) list = <PaneLoading label="Loading memory" />;
  else if (error)
    list = (
      <ErrorState
        inline
        title="Memory couldn't load"
        line={error}
        action={{ label: "Try again", onClick: () => setAttempt((count) => count + 1) }}
      />
    );
  else if (!files.length && !publications.length && !privateItems.length)
    list = <EmptyState inline title="No memory files yet" />;
  else
    list = (
      <>
        {spaceFiles.map((file) => renderFileRow(file, 0))}
        {userFolders.map((folder) => {
          const isCollapsed = collapsed[folder.handle] === true;
          return (
            <div key={folder.handle} className="flex flex-col">
              <TreeRow
                label={folder.handle}
                chevron
                expanded={!isCollapsed}
                icon={<Folder />}
                onOpen={() => setCollapsed((prev) => ({ ...prev, [folder.handle]: !isCollapsed }))}
                end={
                  <Text size="meta" tone="muted">
                    {folder.files.length}
                  </Text>
                }
              />
              {isCollapsed ? null : folder.files.map((file) => renderFileRow(file, 1))}
            </div>
          );
        })}
        {publications.length > 0 ? (
          <div className="mt-2 flex flex-col">
            <Text size="meta" tone="muted" className="px-2 py-1">
              Space publications
            </Text>
            {publications.map((pub) => (
              <TreeRow
                key={pub.id}
                label={pub.title}
                depth={0}
                icon={<Globe />}
                selected={selection?.kind === "publication" && selection.id === pub.id}
                onOpen={() => {
                  setCorrectingId(null);
                  setSelection({ kind: "publication", id: pub.id });
                }}
                end={
                  <RowTools reveal="hover">
                    <IconButton
                      label={`Withdraw ${pub.title}`}
                      onClick={() => handleWithdrawPublication(pub)}
                    >
                      <Trash2 />
                    </IconButton>
                  </RowTools>
                }
              />
            ))}
          </div>
        ) : null}
        {privateItems.length > 0 ? (
          <div className="mt-2 flex flex-col">
            <Text size="meta" tone="muted" className="px-2 py-1">
              Private memory
            </Text>
            {privateItems.map((item) => (
              <TreeRow
                key={item.id}
                label={item.source_ref || item.id}
                depth={0}
                icon={<Lock />}
                selected={selection?.kind === "private" && selection.id === item.id}
                onOpen={() => {
                  setCorrectingId(null);
                  setSelection({ kind: "private", id: item.id });
                }}
                end={
                  <RowTools reveal="hover">
                    <IconButton
                      label={`Delete private memory ${item.source_ref || item.id}`}
                      onClick={() => handleDeletePrivate(item)}
                    >
                      <Trash2 />
                    </IconButton>
                  </RowTools>
                }
              />
            ))}
          </div>
        ) : null}
      </>
    );

  const rail = (
    <div className="flex min-h-0 flex-1 flex-col">
      {creatingFile ? (
        <div className="flex flex-col gap-2 p-2">
          <ChoiceGroup
            label="Where the file goes"
            size="sm"
            fill
            value={newScope}
            onChange={setNewScope}
            options={[
              { value: "user", label: `${myHandle}/` },
              { value: "space", label: "Space root" },
            ]}
          />
          <Input
            autoFocus
            value={newName}
            onChange={(event) => setNewName(event.target.value)}
            placeholder="notes.md"
            aria-label="New memory file name"
            onKeyDown={(event) => {
              if (event.key === "Enter") void handleCreateFile();
              if (event.key === "Escape") {
                event.stopPropagation();
                setCreatingFile(false);
              }
            }}
          />
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="quiet" onClick={() => setCreatingFile(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={!newName.trim() || saving}
              onClick={() => void handleCreateFile()}
            >
              Create
            </Button>
          </div>
        </div>
      ) : null}
      <div className="min-h-0 flex-1 overflow-y-auto p-2">{list}</div>
      <Separator />
      <div className="flex shrink-0 items-center justify-between gap-2 px-3 py-2">
        <Text size="caption" tone="muted">
          Auto memory is on.
        </Text>
        <Text size="caption" tone="muted">
          {files.length} {files.length === 1 ? "file" : "files"}
        </Text>
      </div>
      {workspaceId && workspaceFolder ? (
        <div className="flex shrink-0 px-2 pb-2">
          <Button
            size="sm"
            variant="quiet"
            icon={Download}
            disabled={importing}
            onClick={() => void handleImportWorkspaceMarkdown()}
          >
            {importing ? "Importing..." : "Import workspace Markdown"}
          </Button>
        </div>
      ) : null}
    </div>
  );

  const headerBar =
    selection?.kind === "compose" ? (
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright" full>
            New memory
          </Text>
        }
      />
    ) : selectedFile ? (
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright" full>
            {selectedFile.name}
          </Text>
        }
      >
        <Text size="meta" tone="muted">
          {formatUpdatedTime(selectedFile.updated_at)}
        </Text>
      </FramedBar>
    ) : selectedPublication ? (
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright" full>
            {selectedPublication.title}
          </Text>
        }
      >
        <Text size="meta" tone="muted">
          Rev {selectedPublication.revision}
        </Text>
      </FramedBar>
    ) : selectedPrivate ? (
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright" full>
            {selectedPrivate.source_ref || selectedPrivate.id}
          </Text>
        }
      >
        <Text size="meta" tone="muted">
          Private
        </Text>
      </FramedBar>
    ) : undefined;

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent size="media" aria-describedby={undefined}>
          <DialogHeader>
            <DialogTitle>Memory</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <FramedPage
              autoSaveId="channel-memory"
              start={{
                id: "files",
                label: "Resize the files",
                width: 260,
                keep: true,
                header: (
                  <FramedBar
                    start={
                      <Text size="control" weight="semibold" tone="bright">
                        Files
                      </Text>
                    }
                  >
                    <Button variant="quiet" icon={Plus} onClick={openComposer}>
                      New memory
                    </Button>
                  </FramedBar>
                ),
                content: rail,
              }}
              header={headerBar}
            >
              <section aria-label="Memory editor" className="flex min-h-0 min-w-0 flex-1 flex-col">
                {selection?.kind === "compose" ? (
                  <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
                    <ChoiceGroup
                      label="Memory visibility"
                      size="sm"
                      fill
                      value={composeVisibility}
                      onChange={setComposeVisibility}
                      options={[
                        { value: "private", label: "Private" },
                        { value: "space", label: "Space" },
                      ]}
                    />
                    <Input
                      value={composeTitle}
                      onChange={(event) => setComposeTitle(event.target.value)}
                      placeholder="Memory title"
                      aria-label="Memory title"
                    />
                    <Textarea
                      value={composeBody}
                      onChange={(event) => setComposeBody(event.target.value)}
                      placeholder={
                        composeVisibility === "private"
                          ? "Encrypted private note for your account only..."
                          : "Reviewed decision or fact to share with this Space..."
                      }
                      aria-label="Memory body"
                      className="min-h-32 flex-1 resize-none"
                    />
                    {composeVisibility === "space" ? (
                      <div
                        aria-label="Destination Space preview"
                        className="flex flex-col gap-1.5 rounded-md border border-border-subtle bg-surface-muted p-3"
                      >
                        <Text size="meta" weight="semibold" tone="bright">
                          Destination Space: {destinationSpaceLabel}
                        </Text>
                        <Text size="meta" tone="bright">
                          {composeTitle.trim() || "Untitled memory"}
                        </Text>
                        <Text size="caption" tone="muted">
                          {composeBody.trim() || "Enter the reviewed summary to publish."}
                        </Text>
                        <Text size="caption" tone="muted">
                          Source transcripts and private files remain private. Previously read
                          copies cannot be recalled after withdrawal.
                        </Text>
                      </div>
                    ) : (
                      <Text size="caption" tone="muted">
                        Stored encrypted in your private vault. Never shared with other accounts or
                        Spaces.
                      </Text>
                    )}
                    <div className="flex shrink-0 justify-end gap-2">
                      <Button
                        variant="quiet"
                        disabled={saving}
                        onClick={() =>
                          setSelection(files[0] ? { kind: "file", key: fileKey(files[0]) } : null)
                        }
                      >
                        Cancel
                      </Button>
                      <Button
                        variant="primary"
                        disabled={!composeTitle.trim() || !composeBody.trim() || saving}
                        onClick={() => void handleSubmitMemory()}
                      >
                        {composeVisibility === "space" ? "Publish to Space" : "Save private memory"}
                      </Button>
                    </div>
                  </div>
                ) : selectedFile ? (
                  <>
                    <div className="flex min-w-0 items-center justify-between gap-3 px-3 pt-3">
                      <Text size="meta" tone="muted" className="min-w-0" full>
                        {selectedFile.path}
                      </Text>
                      <Text size="meta" tone="muted">
                        {contributorLabel(selectedFile)}
                      </Text>
                    </div>
                    <div className="flex min-h-0 flex-1 p-3">
                      <Textarea
                        aria-label={`Contents of ${selectedFile.name}`}
                        value={draft}
                        onChange={(event) => setDraft(event.target.value)}
                        placeholder="Write Markdown notes for this Space and agent..."
                        className="h-full min-h-0 flex-1 resize-none"
                      />
                    </div>
                    {dirty ? (
                      <div className="flex shrink-0 justify-end gap-2 px-3 pb-3">
                        <Button
                          variant="quiet"
                          disabled={saving}
                          onClick={() => setDraft(selectedFile.content)}
                        >
                          Discard
                        </Button>
                        <Button
                          variant="primary"
                          disabled={saving}
                          onClick={() => void handleSaveFile()}
                        >
                          Save changes
                        </Button>
                      </div>
                    ) : null}
                  </>
                ) : selectedPublication ? (
                  <div className="flex min-h-0 flex-1 flex-col gap-3 p-3">
                    <div className="flex items-center justify-between gap-2">
                      <Text size="meta" tone="muted">
                        Published by{" "}
                        {selectedPublication.published_by_name || selectedPublication.published_by}
                        {selectedPublication.source_ref
                          ? ` · ref ${selectedPublication.source_ref}`
                          : ""}
                      </Text>
                      <div className="flex items-center gap-1.5">
                        {correctingId !== selectedPublication.id ? (
                          <Button
                            size="sm"
                            variant="quiet"
                            icon={Pencil}
                            onClick={() => handleStartCorrection(selectedPublication)}
                          >
                            Correct
                          </Button>
                        ) : null}
                        <Button
                          size="sm"
                          variant="quiet"
                          icon={Trash2}
                          onClick={() => handleWithdrawPublication(selectedPublication)}
                        >
                          Withdraw
                        </Button>
                      </div>
                    </div>
                    {correctingId === selectedPublication.id ? (
                      <>
                        <Input
                          value={correctTitle}
                          onChange={(event) => setCorrectTitle(event.target.value)}
                          aria-label="Corrected title"
                        />
                        <Textarea
                          value={correctBody}
                          onChange={(event) => setCorrectBody(event.target.value)}
                          aria-label="Corrected body"
                          className="min-h-32 flex-1 resize-none"
                        />
                        <div className="flex justify-end gap-2">
                          <Button
                            size="sm"
                            variant="quiet"
                            disabled={saving}
                            onClick={() => setCorrectingId(null)}
                          >
                            Cancel
                          </Button>
                          <Button
                            size="sm"
                            variant="primary"
                            disabled={!correctTitle.trim() || !correctBody.trim() || saving}
                            onClick={() => void handleSaveCorrection(selectedPublication)}
                          >
                            Save correction
                          </Button>
                        </div>
                      </>
                    ) : (
                      <div className="flex flex-1 flex-col gap-2 overflow-y-auto">
                        <Text size="body" tone="bright">
                          {selectedPublication.body}
                        </Text>
                      </div>
                    )}
                  </div>
                ) : selectedPrivate ? (
                  <div className="flex min-h-0 flex-1 flex-col gap-3 p-3">
                    <div className="flex items-center justify-between gap-2">
                      <Text size="meta" tone="muted">
                        Private encrypted memory · rev {selectedPrivate.revision}
                      </Text>
                      <Button
                        size="sm"
                        variant="quiet"
                        icon={Trash2}
                        onClick={() => handleDeletePrivate(selectedPrivate)}
                      >
                        Delete
                      </Button>
                    </div>
                    <Text size="caption" tone="muted">
                      Blob: {selectedPrivate.blob_id}
                      {selectedPrivate.source_ref ? ` · Source: ${selectedPrivate.source_ref}` : ""}
                    </Text>
                  </div>
                ) : (
                  <EmptyState
                    title="No memory selected"
                    action={{ label: "New memory", onClick: openComposer }}
                  />
                )}
              </section>
            </FramedPage>
          </DialogBody>
        </DialogContent>
      </Dialog>
      {confirmDialog}
    </>
  );
}
