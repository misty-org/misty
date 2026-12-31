import { useCallback, useEffect, useState } from "react";
import { FolderSync, RefreshCw, Upload } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Input,
  ListRow,
  Text,
  Badge,
  notify,
} from "@misty-ui/desktop";
import { pickPaths } from "@/shared/lib/filePick";
import { artifactsAPI, type DiskArtifactEntry } from "@/features/spaces/api/artifacts";
import { loadSpaceArtifacts } from "@/features/spaces/artifacts/useSpaceArtifacts";

const STORAGE_KEY = "misty.library.diskMirrorFolder";

function readSavedFolder(spaceId: string): string {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return "";
    const parsed = JSON.parse(raw) as Record<string, string>;
    return parsed[spaceId] ?? "";
  } catch {
    return "";
  }
}

function saveFolder(spaceId: string, folder: string) {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    const parsed = raw ? (JSON.parse(raw) as Record<string, string>) : {};
    parsed[spaceId] = folder;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(parsed));
  } catch {
    // ignore storage failures
  }
}

export function LibraryDiskSyncDialog({
  open,
  spaceId,
  artifactIds,
  onClose,
}: {
  open: boolean;
  spaceId: string;
  artifactIds?: string[];
  onClose(): void;
}) {
  const [workspaceDir, setWorkspaceDir] = useState(() => readSavedFolder(spaceId));
  const [entries, setEntries] = useState<DiskArtifactEntry[]>([]);
  const [busy, setBusy] = useState<"sync" | "status" | "push" | null>(null);
  const [error, setError] = useState("");

  const refreshStatus = useCallback(
    async (folder: string) => {
      if (!folder.trim()) {
        setEntries([]);
        return;
      }
      setBusy("status");
      setError("");
      try {
        const list = await artifactsAPI.diskStatus(spaceId, folder.trim());
        setEntries(list);
      } catch (cause) {
        setError(cause instanceof Error ? cause.message : "Could not inspect mirror folder.");
      } finally {
        setBusy(null);
      }
    },
    [spaceId],
  );

  useEffect(() => {
    if (!open) return;
    const saved = readSavedFolder(spaceId);
    setWorkspaceDir(saved);
    if (saved) void refreshStatus(saved);
  }, [open, refreshStatus, spaceId]);

  const browse = async () => {
    try {
      const [picked] = await pickPaths({
        folders: true,
        title: "Choose a workspace folder",
        start: workspaceDir.trim() || undefined,
      });
      if (picked && picked.trim()) {
        setWorkspaceDir(picked);
        saveFolder(spaceId, picked);
        void refreshStatus(picked);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not open folder picker.");
    }
  };

  const syncDown = async () => {
    const folder = workspaceDir.trim();
    if (!folder) {
      setError("Pick a workspace folder first.");
      return;
    }
    saveFolder(spaceId, folder);
    setBusy("sync");
    setError("");
    try {
      const res = await artifactsAPI.diskSync(spaceId, folder, artifactIds);
      setEntries(res.synced);
      notify({
        message: `Mirrored ${res.synced.length} document${res.synced.length === 1 ? "" : "s"} to .misty/artifacts.`,
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Sync failed.");
    } finally {
      setBusy(null);
    }
  };

  const pushBack = async () => {
    const folder = workspaceDir.trim();
    if (!folder) return;
    setBusy("push");
    setError("");
    try {
      const res = await artifactsAPI.diskPush(spaceId, folder);
      await loadSpaceArtifacts(spaceId, true);
      await refreshStatus(folder);
      if (res.errors.length) {
        setError(res.errors.join(" "));
      }
      if (res.pushed.length) {
        notify({
          message: `Pushed ${res.pushed.length} document${res.pushed.length === 1 ? "" : "s"} back to the Library.`,
        });
      } else if (!res.errors.length) {
        notify({ message: "No local edits to push." });
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Push failed.");
    } finally {
      setBusy(null);
    }
  };

  const dirtyCount = entries.filter((entry) => entry.status !== "clean").length;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>Mirror documents as files</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Text size="meta" tone="muted" wrap>
            Mirrors Library documents into{" "}
            <Text bare tone="default">
              .misty/artifacts/&lt;slug&gt;/index.md
            </Text>{" "}
            inside your workspace so any CLI agent or editor can read and edit them with normal file
            tools.
          </Text>
          <div className="flex items-center gap-2">
            <Input
              aria-label="Workspace folder"
              placeholder="/path/to/your/workspace"
              className="flex-1"
              value={workspaceDir}
              onChange={(event) => {
                setWorkspaceDir(event.target.value);
                saveFolder(spaceId, event.target.value);
              }}
            />
            <Button variant="secondary" onClick={() => void browse()}>
              Browse
            </Button>
          </div>
          {error ? (
            <Text size="meta" tone="danger" wrap>
              {error}
            </Text>
          ) : null}
          <div className="max-h-64 overflow-y-auto rounded-md border">
            {entries.length ? (
              entries.map((entry) => (
                <ListRow
                  key={entry.slug}
                  label={entry.name}
                  description={entry.file_path}
                  trailing={
                    <Badge variant="outline">
                      {entry.status === "modified"
                        ? "Modified"
                        : entry.status === "new"
                          ? "New"
                          : `v${entry.version}`}
                    </Badge>
                  }
                />
              ))
            ) : (
              <EmptyState
                inline
                title="Not mirrored yet"
                line="Click Pull to mirror Space documents into this folder."
              />
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button
            variant="secondary"
            icon={RefreshCw}
            disabled={busy !== null || !workspaceDir.trim()}
            onClick={() => void refreshStatus(workspaceDir)}
          >
            Check changes
          </Button>
          <Button
            variant="secondary"
            icon={FolderSync}
            disabled={busy !== null || !workspaceDir.trim()}
            onClick={() => void syncDown()}
          >
            Pull to folder
          </Button>
          <Button
            icon={Upload}
            disabled={busy !== null || !workspaceDir.trim() || dirtyCount === 0}
            onClick={() => void pushBack()}
          >
            {dirtyCount > 0
              ? `Push ${dirtyCount} change${dirtyCount === 1 ? "" : "s"}`
              : "Push changes"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
