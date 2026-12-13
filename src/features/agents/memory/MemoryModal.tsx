import { useEffect, useMemo, useState } from "react";
import { FileText, Folder, Plus, Trash2 } from "lucide-react";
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

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

export interface MemoryModalProps {
  open: boolean;
  onOpenChange(open: boolean): void;
  spaceId: string;
  channelId: string;
  channelName?: string;
}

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

export function MemoryModal({
  open,
  onOpenChange,
  spaceId,
  channelId,
}: MemoryModalProps) {
  const me = useUserStore((state) => state.me);
  const myHandle = useMemo(() => normalizeHandle(me?.username), [me?.username]);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const [files, setFiles] = useState<ChannelMemoryFile[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [creating, setCreating] = useState(false);
  const [newScope, setNewScope] = useState<"space" | "user">("user");
  const [newName, setNewName] = useState("");

  useEffect(() => {
    if (!open || !spaceId || !channelId) return;
    let active = true;
    setLoading(true);
    setError(null);
    void memoryAPI
      .list(spaceId, channelId)
      .then((loaded) => {
        if (!active) return;
        setFiles(loaded);
        if (loaded.length > 0) {
          setSelectedKey((prev) => {
            const exists = prev && loaded.some((f) => fileKey(f) === prev);
            return exists ? prev : fileKey(loaded[0]);
          });
        } else {
          setSelectedKey(null);
        }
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

  const selected = useMemo(
    () => files.find((item) => fileKey(item) === selectedKey) ?? null,
    [files, selectedKey],
  );

  const selectedContent = selected?.content ?? "";
  useEffect(() => {
    setDraft(selectedContent);
  }, [selected?.id, selected?.version, selectedContent]);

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

  const dirty = selected !== null && draft !== selected.content;

  const handleSave = async () => {
    if (!selected || !dirty || saving) return;
    setSaving(true);
    try {
      const updated = await memoryAPI.put(spaceId, channelId, {
        owner_handle: selected.owner_handle,
        name: selected.name,
        content: draft,
        expected_version: selected.version,
      });
      setFiles((prev) => prev.map((f) => (fileKey(f) === fileKey(updated) ? updated : f)));
      setDraft(updated.content);
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleCreate = async () => {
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
        const filtered = prev.filter((f) => fileKey(f) !== key);
        return [...filtered, created];
      });
      setSelectedKey(fileKey(created));
      setDraft(created.content);
      setNewName("");
      setCreating(false);
    } catch (err: unknown) {
      notify({ message: errorText(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = (file: ChannelMemoryFile) => {
    void confirm({
      title: `Delete ${file.name}?`,
      what: `This removes ${file.path} for everyone in this Space. This can't be undone.`,
      onConfirm: async () => {
        await memoryAPI.remove(spaceId, channelId, file.owner_handle, file.name);
        setFiles((prev) => {
          const next = prev.filter((item) => fileKey(item) !== fileKey(file));
          if (selectedKey === fileKey(file)) {
            setSelectedKey(next[0] ? fileKey(next[0]) : null);
          }
          return next;
        });
      },
    });
  };

  const renderFileRow = (file: ChannelMemoryFile, depth: number) => (
    <TreeRow
      key={fileKey(file)}
      label={file.name}
      depth={depth}
      icon={<FileText />}
      selected={fileKey(file) === selectedKey}
      onOpen={() => setSelectedKey(fileKey(file))}
      end={
        <RowTools reveal="hover">
          <IconButton label={`Delete ${file.name}`} onClick={() => handleDelete(file)}>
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
  else if (!files.length) list = <EmptyState inline title="No memory files yet" />;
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
                onOpen={() =>
                  setCollapsed((prev) => ({ ...prev, [folder.handle]: !isCollapsed }))
                }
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
      </>
    );

  const rail = (
    <div className="flex min-h-0 flex-1 flex-col">
      {creating ? (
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
              if (event.key === "Enter") void handleCreate();
              if (event.key === "Escape") {
                event.stopPropagation();
                setCreating(false);
              }
            }}
          />
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="quiet" onClick={() => setCreating(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={!newName.trim() || saving}
              onClick={() => void handleCreate()}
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
    </div>
  );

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
                    <Button
                      variant="quiet"
                      icon={Plus}
                      onClick={() => setCreating((value) => !value)}
                    >
                      New file
                    </Button>
                  </FramedBar>
                ),
                content: rail,
              }}
              header={
                selected ? (
                  <FramedBar
                    start={
                      <Text size="control" weight="semibold" tone="bright" full>
                        {selected.name}
                      </Text>
                    }
                  >
                    <Text size="meta" tone="muted">
                      {formatUpdatedTime(selected.updated_at)}
                    </Text>
                  </FramedBar>
                ) : undefined
              }
            >
              <section aria-label="Memory editor" className="flex min-h-0 min-w-0 flex-1 flex-col">
                {selected ? (
                  <>
                    <div className="flex min-w-0 items-center justify-between gap-3 px-3 pt-3">
                      <Text size="meta" tone="muted" className="min-w-0" full>
                        {selected.path}
                      </Text>
                      <Text size="meta" tone="muted">
                        {contributorLabel(selected)}
                      </Text>
                    </div>
                    <div className="flex min-h-0 flex-1 p-3">
                      <Textarea
                        aria-label={`Contents of ${selected.name}`}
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
                          onClick={() => setDraft(selected.content)}
                        >
                          Discard
                        </Button>
                        <Button
                          variant="primary"
                          disabled={saving}
                          onClick={() => void handleSave()}
                        >
                          Save changes
                        </Button>
                      </div>
                    ) : null}
                  </>
                ) : (
                  <EmptyState
                    title="No file selected"
                    action={{ label: "New file", onClick: () => setCreating(true) }}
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
