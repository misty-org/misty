import { useCallback, useEffect, useMemo, useState } from "react";
import { Check, FileDiff, GitBranch, Link2, RefreshCw, SlidersHorizontal } from "lucide-react";
import {
  ActivityRow,
  IconButton,
  MenuItem,
  Text,
  ToolLines,
  Tooltip,
} from "@misty/ui";
import { resolveEnvironment, useEnvironmentStore } from "@/features/environment";
import { useSessionRegistry } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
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
        .join(" · ")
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
            <IconButton size="sm" label="Refresh branch" disabled={busy} onClick={refresh}>
              <RefreshCw />
            </IconButton>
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

export function ResolvedEnvironmentRows({
  conversationId,
  agent,
  workingFolder,
}: {
  conversationId: string;
  agent: AgentProfile;
  workingFolder?: string;
}) {
  const session = useSessionRegistry(
    (s) => s.sessionsById[conversationId] ?? s.findByRuntimeId(conversationId),
  );
  const presets = useEnvironmentStore((s) => s.presets);
  const workspaceOverrides = useEnvironmentStore((s) => s.workspaceOverrides);
  const sessionOverrides = useEnvironmentStore((s) => s.sessionOverrides);
  const setWorkspacePreset = useEnvironmentStore((s) => s.setWorkspacePreset);

  const sessionId = session?.sessionId ?? conversationId;
  const workspaceId = session?.workspaceId ?? "";
  const checkoutId = session?.checkoutId ?? "default";
  const wsOverride = workspaceId ? workspaceOverrides[workspaceId] : undefined;
  const preset = wsOverride?.presetId
    ? (presets.find((p) => p.presetId === wsOverride.presetId) ?? null)
    : null;
  const sessOverride = sessionOverrides[sessionId];

  const resolved = useMemo(
    () =>
      resolveEnvironment({
        sessionId,
        workspaceId,
        checkoutId,
        preset,
        workspaceOverride: wsOverride,
        sessionOverride: sessOverride,
        device: {
          deviceId: session?.activeDeviceId ?? "local",
          deviceName: session?.activeDeviceName ?? "This computer",
          kind:
            session?.activeDeviceId && session.activeDeviceId !== "local" ? "remote" : "local",
          online: true,
          maxApprovalPolicy: "full_access",
          installedProviders: [],
          authenticatedProviders: [],
          grantedFolders: workingFolder ? [{ path: workingFolder, access: "read_write" }] : [],
          installedMcpServers: [],
          authenticatedConnectors: [],
          approvedBrowserSites: [],
          checkoutPath: workingFolder ?? null,
          isGit: Boolean(session?.checkoutLabel && session.checkoutLabel !== "default"),
          branch: session?.checkoutLabel ?? null,
          worktreeName: null,
        },
        systemDefaults: {
          provider: session?.provider || agent.engine || "claude",
          model: session?.model || agent.engine_model || "",
        },
      }),
    [
      sessionId,
      workspaceId,
      checkoutId,
      preset,
      wsOverride,
      sessOverride,
      session,
      workingFolder,
      agent.engine,
      agent.engine_model,
    ],
  );

  return (
    <>
      {session?.linkedTaskKey ? (
        <ActivityRow icon={Link2} label="Task" value={session.linkedTaskKey} />
      ) : null}

      {presets.length > 0 && workspaceId ? (
        <ActivityRow
          icon={SlidersHorizontal}
          label="Preset"
          value={preset?.name ?? "None"}
          menuLabel="Preset"
          menu={
            <>
              <MenuItem
                icon={!wsOverride?.presetId ? <Check /> : undefined}
                label="None"
                onSelect={() => setWorkspacePreset(workspaceId, null)}
              />
              {presets.map((p) => (
                <MenuItem
                  key={p.presetId}
                  icon={wsOverride?.presetId === p.presetId ? <Check /> : undefined}
                  label={p.name}
                  onSelect={() => setWorkspacePreset(workspaceId, p.presetId)}
                />
              ))}
            </>
          }
        />
      ) : null}

      <EnvironmentGitRows conversationId={conversationId} workingFolder={workingFolder} />

      {resolved.diagnostics.length > 0 ? (
        <div className="mt-1 flex flex-col gap-1">
          {resolved.diagnostics.slice(0, 3).map((diag, idx) => (
            <Text
              key={`${diag.kind}-${idx}`}
              size="caption"
              wrap
              className={diag.severity === "blocked" ? "text-tone-red" : "text-tone-amber"}
            >
              {diag.message}
            </Text>
          ))}
        </div>
      ) : null}
    </>
  );
}
