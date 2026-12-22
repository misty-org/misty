import { useCallback, useEffect, useState } from "react";
import { FileDiff, GitBranch, Link2, RefreshCw } from "lucide-react";
import { ActivityRow, IconButton, RowTools, ToolLines, Tooltip } from "@misty/ui";
import { useSessionRegistry } from "@/features/sessions";
import { useChatChanges } from "./chat_activity_api";
import { repositoryForgeAPI, type GitRepoStatus } from "./repository_forge_api";
import { useSidePanel } from "./side_panel_store";

function useEnvironmentGitStatus(folder?: string | null) {
  const [status, setStatus] = useState<{ folder: string; data: GitRepoStatus } | null>(null);
  const [busy, setBusy] = useState(false);
  const load = useCallback(async () => {
    if (!folder) return;
    setBusy(true);
    try {
      const data = await repositoryForgeAPI.status(folder);
      setStatus({ folder, data });
    } catch {
      setStatus(null);
    } finally {
      setBusy(false);
    }
  }, [folder]);
  useEffect(() => {
    void load();
  }, [load]);
  return {
    status: folder && status?.folder === folder ? status.data : null,
    busy,
    refresh: () => void load(),
  };
}

function EnvironmentGitRows({
  conversationId,
  workingFolder,
}: {
  conversationId: string;
  workingFolder?: string;
}) {
  const { status, busy, refresh } = useEnvironmentGitStatus(workingFolder);
  const changes = useChatChanges(conversationId);
  const places = changes.data?.places ?? [];
  const added = places.reduce(
    (sum, place) => sum + place.files.reduce((fileSum, file) => fileSum + file.added, 0),
    0,
  );
  const removed = places.reduce(
    (sum, place) => sum + place.files.reduce((fileSum, file) => fileSum + file.removed, 0),
    0,
  );
  const hasDiffs = added > 0 || removed > 0;

  if (!status && !hasDiffs) return null;

  const staged = status?.staged.length ?? 0;
  const unstaged = status?.unstaged.length ?? 0;
  const untracked = status?.untracked.length ?? 0;
  const changedFiles = status
    ? new Set([
        ...status.staged.map((f) => f.path),
        ...status.unstaged.map((f) => f.path),
        ...status.untracked,
      ]).size
    : 0;
  const clean = changedFiles === 0;
  const ahead = status?.ahead ?? 0;
  const behind = status?.behind ?? 0;
  const tooltip = status
    ? [
        status.branch || "Detached HEAD",
        staged ? `${staged} staged` : "",
        unstaged ? `${unstaged} modified` : "",
        untracked ? `${untracked} untracked` : "",
        ahead ? `${ahead} ahead` : "",
        behind ? `${behind} behind` : "",
        clean ? "Clean working tree" : "",
      ]
        .filter(Boolean)
        .join(", ")
    : "";

  return (
    <>
      {status ? (
        <ActivityRow
          icon={GitBranch}
          label={
            <Tooltip content={tooltip}>
              <span>{status.branch || "Detached HEAD"}</span>
            </Tooltip>
          }
          value={
            ahead > 0 || behind > 0 ? (
              <span className="flex items-center gap-2 tabular-nums">
                {ahead > 0 ? <span className="text-tone-green">↑{ahead}</span> : null}
                {behind > 0 ? <span className="text-tone-red">↓{behind}</span> : null}
              </span>
            ) : undefined
          }
          end={
            <RowTools>
              <IconButton label="Refresh branch" disabled={busy} onClick={refresh}>
                <RefreshCw />
              </IconButton>
            </RowTools>
          }
          onOpen={() => useSidePanel.getState().open("changes")}
        />
      ) : null}
      {hasDiffs ? (
        <ActivityRow
          icon={FileDiff}
          label="Changes"
          value={<ToolLines added={added} removed={removed} />}
          onOpen={() => useSidePanel.getState().open("changes")}
        />
      ) : null}
    </>
  );
}

export function ChatGitRows({
  conversationId,
  workingFolder,
}: {
  conversationId: string;
  workingFolder?: string;
}) {
  const task = useSessionRegistry(
    (s) => (s.sessionsById[conversationId] ?? s.findByRuntimeId(conversationId))?.linkedTaskKey,
  );
  return (
    <>
      {task ? <ActivityRow icon={Link2} label="Task" value={task} /> : null}
      <EnvironmentGitRows conversationId={conversationId} workingFolder={workingFolder} />
    </>
  );
}
