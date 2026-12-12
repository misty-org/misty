import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronRight, FileText, Folder, Plus, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  Input,
  OverflowFadeText,
  PaneLoading,
  Pressable,
  Text,
  Textarea,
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
  channelName,
}: MemoryModalProps) {
  const me = useUserStore((state) => state.me);
  const myHandle = useMemo(() => normalizeHandle(me?.username), [me?.username]);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const [files, setFiles] = useState<ChannelMemoryFile[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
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
  }, [open, spaceId, channelId]);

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

  const renderFileRow = (file: ChannelMemoryFile, indented: boolean) => {
    const active = fileKey(file) === selectedKey;
    return (
      <div
        key={fileKey(file)}
        className={`group flex items-center gap-1 rounded-[var(--radius-sm)] pr-1 transition-colors ${
          indented ? "pl-5" : "pl-0"
        } ${
          active
            ? "bg-[var(--surface-selected)] text-[var(--ink-primary)]"
            : "text-[var(--ink-secondary)] hover:bg-[var(--surface-hover)] hover:text-[var(--ink-primary)]"
        }`}
      >
        <Pressable
          className="flex min-w-0 flex-1 items-center gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-meta"
          onClick={() => setSelectedKey(fileKey(file))}
        >
          {!indented ? <span className="inline-block w-4 shrink-0" aria-hidden="true" /> : null}
          <FileText aria-hidden="true" />
          <OverflowFadeText>{file.name}</OverflowFadeText>
        </Pressable>
        <IconButton
          label={`Delete ${file.name}`}
          size="sm"
          className="opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
          onClick={() => handleDelete(file)}
        >
          <Trash2 />
        </IconButton>
      </div>
    );
  };

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent
          size="xl"
          className="flex h-[78vh] max-w-4xl flex-col gap-0 overflow-hidden p-0"
        >
          <DialogHeader className="shrink-0 border-b border-[var(--line-hairline)] px-5 py-3.5">
            <DialogTitle>Memory</DialogTitle>
            <DialogDescription>
              {channelName
                ? `Markdown notes shared across ${channelName} and this Space.`
                : "Markdown notes shared across this channel and Space."}
            </DialogDescription>
          </DialogHeader>

          <div className="flex min-h-0 flex-1 overflow-hidden">
            <aside
              aria-label="Memory files"
              className="flex w-64 shrink-0 flex-col border-r border-[var(--line-hairline)] bg-[var(--surface-subtle)]"
            >
              <div className="flex items-center justify-between px-3 py-2.5">
                <Text size="meta" tone="muted" weight="medium">
                  Files
                </Text>
                <Button variant="quiet" size="sm" onClick={() => setCreating((value) => !value)}>
                  <Plus />
                  New file
                </Button>
              </div>

              {creating ? (
                <div className="mx-2.5 mb-2 flex flex-col gap-2 rounded-[var(--radius-md)] border border-[var(--line-hairline)] bg-[var(--surface-raised)] p-2.5">
                  <div className="flex gap-1">
                    <Button
                      size="sm"
                      variant={newScope === "user" ? "secondary" : "quiet"}
                      className="flex-1"
                      onClick={() => setNewScope("user")}
                    >
                      {myHandle}/
                    </Button>
                    <Button
                      size="sm"
                      variant={newScope === "space" ? "secondary" : "quiet"}
                      className="flex-1"
                      onClick={() => setNewScope("space")}
                    >
                      Space root
                    </Button>
                  </div>
                  <Input
                    value={newName}
                    onChange={(event) => setNewName(event.target.value)}
                    placeholder="notes.md"
                    aria-label="New memory file name"
                    onKeyDown={(event) => {
                      if (event.key === "Enter") void handleCreate();
                      if (event.key === "Escape") setCreating(false);
                    }}
                  />
                  <div className="flex justify-end gap-1.5">
                    <Button size="sm" variant="quiet" onClick={() => setCreating(false)}>
                      Cancel
                    </Button>
                    <Button
                      size="sm"
                      disabled={!newName.trim() || saving}
                      onClick={() => void handleCreate()}
                    >
                      Create
                    </Button>
                  </div>
                </div>
              ) : null}

              <div className="flex-1 overflow-y-auto px-2 pb-2">
                {loading ? (
                  <PaneLoading label="Loading memory" />
                ) : error ? (
                  <div className="p-3">
                    <Text size="meta" tone="danger">
                      {error}
                    </Text>
                  </div>
                ) : files.length === 0 ? (
                  <div className="px-2 py-6 text-center">
                    <Text size="meta" tone="muted">
                      No memory files yet.
                    </Text>
                  </div>
                ) : (
                  <div className="flex flex-col gap-0.5">
                    {spaceFiles.map((file) => renderFileRow(file, false))}
                    {userFolders.map((folder) => {
                      const isCollapsed = collapsed[folder.handle] === true;
                      return (
                        <div key={folder.handle} className="flex flex-col gap-0.5">
                          <Pressable
                            className="flex items-center gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-meta font-medium text-[var(--ink-secondary)]"
                            onClick={() =>
                              setCollapsed((prev) => ({
                                ...prev,
                                [folder.handle]: !isCollapsed,
                              }))
                            }
                          >
                            {isCollapsed ? <ChevronRight /> : <ChevronDown />}
                            <Folder />
                            <OverflowFadeText>{folder.handle}</OverflowFadeText>
                            <span className="ml-auto text-micro font-normal text-[var(--ink-tertiary)]">
                              {folder.files.length}
                            </span>
                          </Pressable>
                          {!isCollapsed
                            ? folder.files.map((file) => renderFileRow(file, true))
                            : null}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              <div className="flex shrink-0 items-center justify-between border-t border-[var(--line-hairline)] px-3 py-2.5">
                <Text size="caption" tone="muted">
                  Auto memory is on.
                </Text>
                <Text size="caption" tone="muted">
                  {files.length} {files.length === 1 ? "file" : "files"}
                </Text>
              </div>
            </aside>

            <section
              aria-label="Memory editor"
              className="relative flex min-h-0 min-w-0 flex-1 flex-col bg-[var(--surface-base)]"
            >
              {selected ? (
                <>
                  <header className="flex shrink-0 flex-col gap-1 border-b border-[var(--line-hairline)] px-5 py-3.5">
                    <div className="flex items-baseline justify-between gap-4">
                      <OverflowFadeText className="text-control font-semibold text-[var(--ink-primary)]">
                        {selected.name}
                      </OverflowFadeText>
                      <Text size="caption" tone="muted" className="shrink-0">
                        {formatUpdatedTime(selected.updated_at)}
                      </Text>
                    </div>
                    <div className="flex items-baseline justify-between gap-4">
                      <OverflowFadeText className="text-caption text-[var(--ink-tertiary)]">
                        {selected.path}
                      </OverflowFadeText>
                      <Text size="caption" tone="muted" className="shrink-0">
                        {contributorLabel(selected)}
                      </Text>
                    </div>
                  </header>

                  <div className="relative flex min-h-0 flex-1 flex-col">
                    <Textarea
                      aria-label={`Contents of ${selected.name}`}
                      value={draft}
                      onChange={(event) => setDraft(event.target.value)}
                      placeholder="Write Markdown notes for this Space and agent..."
                      className="h-full min-h-0 flex-1 resize-none rounded-none border-0 bg-transparent px-5 py-4 text-meta leading-relaxed shadow-none"
                    />
                    {dirty ? (
                      <div className="absolute bottom-4 right-5 flex items-center gap-2 rounded-[var(--radius-md)] border border-[var(--line-hairline)] bg-[var(--surface-raised)] p-1.5 shadow-[var(--shadow-md)]">
                        <Button
                          size="sm"
                          variant="quiet"
                          disabled={saving}
                          onClick={() => setDraft(selected.content)}
                        >
                          Discard
                        </Button>
                        <Button size="sm" disabled={saving} onClick={() => void handleSave()}>
                          Save changes
                        </Button>
                      </div>
                    ) : null}
                  </div>
                </>
              ) : (
                <div className="flex flex-1 items-center justify-center p-6">
                  <EmptyState
                    title="No file selected"
                    line="Select a Markdown memory file on the left, or create a new one."
                    action={{ label: "New file", onClick: () => setCreating(true) }}
                  />
                </div>
              )}
            </section>
          </div>
        </DialogContent>
      </Dialog>
      {confirmDialog}
    </>
  );
}
