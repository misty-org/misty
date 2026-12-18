import { useMemo, useState } from "react";
import {
  Activity,
  Archive,
  CheckSquare,
  Files,
  FolderGit2,
  FolderOpen,
  GitBranch,
  Network,
  Plug,
  ShieldCheck,
} from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  NavRow,
  NavRowLabel,
  OptionSelect,
  OverflowFadeText,
  SearchField,
  Text,
} from "@misty/ui";
import { openRouteEvent } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useWindowSpace } from "@/features/spaces";
import { searchIndexedTranscripts } from "@/features/agents";
import { usePluginPanels } from "@/features/plugins/plugin_surfaces";
import { PluginPanelHost } from "@/features/plugins/PluginPanelHost";
import { globalPagePath } from "./shell_modes";
import { useRepositoryRegistry } from "./workbench/repository_registry";
import {
  requestWorkspace,
  useWorkspaceCatalog,
  workspacePath,
} from "./workbench/workspaces/catalog";
import { useWorkspaceFolder } from "./workbench/workspaces/workspace_folder";
import { useCheckoutReports } from "./workbench/workspaces/workspace_checkout_status";
import { WorkspaceInspectorPanel } from "./workbench/workspaces/WorkspaceInspectorPanel";
import { RemotePortsSummary } from "./workbench/RemotePortsSummary";

function navigateRoute(route: string) {
  window.dispatchEvent(new CustomEvent(openRouteEvent, { detail: { route } }));
}

export function RightSidebarPortsPanel({
  scope,
  activeWorkspaceId,
  onClose,
}: {
  scope: string;
  activeWorkspaceId?: string;
  onClose(): void;
}) {
  const catalog = useWorkspaceCatalog(scope);
  const space = useWindowSpace();
  if (!hasTauriInternals()) {
    return (
      <div className="flex min-h-0 flex-1 flex-col p-3">
        <EmptyState
          icon={Network}
          title="Ports"
          line="Local and SSH-forwarded ports bound to your worktrees appear here on desktop."
        />
      </div>
    );
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <WorkspaceInspectorPanel
        inline
        scope={scope}
        entries={catalog.items}
        active={activeWorkspaceId}
        spaceId={space?.id ?? null}
        onClose={onClose}
      />
      <RemotePortsSummary scope={scope} />
    </div>
  );
}

export function RightSidebarPluginsPanel() {
  const panels = usePluginPanels();
  const [selectedKey, setSelectedKey] = useState<string>("");
  const active = panels.find((item) => item.panelKey === selectedKey) ?? panels[0];

  if (!active) {
    return (
      <div className="flex min-h-0 flex-1 flex-col p-3">
        <EmptyState
          icon={Plug}
          title="Plugin Panels"
          line="Installed Misty, Orca, and Herdr plugin panels appear here."
          action={{
            label: "Manage plugins",
            onClick: () => navigateRoute(globalPagePath("plugins")),
          }}
        />
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-2">
      {panels.length > 1 && (
        <OptionSelect
          aria-label="Select plugin panel"
          value={active.panelKey}
          options={panels.map((p) => ({ value: p.panelKey, label: p.title }))}
          onValueChange={setSelectedKey}
        />
      )}
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
        <PluginPanelHost panel={active} />
      </div>
    </div>
  );
}

export function RightSidebarAiVaultPanel({ scope }: { scope: string }) {
  const [query, setQuery] = useState("");
  const catalog = useWorkspaceCatalog(scope);
  const needle = query.trim().toLowerCase();
  const entries = useMemo(
    () =>
      [...catalog.items]
        .sort((a, b) => (b.lastActivityAt ?? 0) - (a.lastActivityAt ?? 0))
        .filter(
          (item) =>
            !needle ||
            item.name.toLowerCase().includes(needle) ||
            item.status.toLowerCase().includes(needle),
        ),
    [catalog.items, needle],
  );

  const transcriptHits = useMemo(
    () => (needle ? searchIndexedTranscripts(scope, needle, 10) : []),
    [scope, needle],
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
      <SearchField
        aria-label="Search AI Vault"
        placeholder="Search archived sessions..."
        value={query}
        onChange={(event) => setQuery(event.target.value)}
      />
      {entries.length === 0 && transcriptHits.length === 0 ? (
        <EmptyState
          icon={Archive}
          title={needle ? "No matching sessions" : "AI Vault is empty"}
          line="Indexed agent sessions and transcripts across your worktrees appear here."
        />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto">
          {transcriptHits.map((hit) => (
            <div
              key={`${hit.threadId}:${hit.messageId}`}
              className="flex flex-col gap-0.5 rounded-[var(--radius-sm)] border border-[var(--border)] px-2.5 py-2"
            >
              <OverflowFadeText className="text-caption font-medium">{hit.title}</OverflowFadeText>
              <Text size="meta" tone="muted" wrap>
                {hit.excerpt}
              </Text>
            </div>
          ))}
          {entries.map((item) => (
            <NavRow key={item.id} tall onClick={() => navigateRoute(workspacePath(null, item.id))}>
              <span className="flex min-w-0 flex-1 flex-col">
                <NavRowLabel>{item.name}</NavRowLabel>
                <Text size="meta" tone="muted">
                  {item.archived ? "Archived" : item.sleeping ? "Sleeping" : "Active"}
                </Text>
              </span>
              <Badge>{item.status}</Badge>
            </NavRow>
          ))}
        </div>
      )}
    </div>
  );
}

export function RightSidebarFilesPanel({
  scope,
  activeWorkspaceId,
}: {
  scope: string;
  activeWorkspaceId?: string;
}) {
  const folder = useWorkspaceFolder(scope, activeWorkspaceId);
  const repos = useRepositoryRegistry(scope);

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
      {folder && (
        <div className="flex flex-col gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] p-2.5">
          <Text size="meta" tone="muted">
            Active checkout
          </Text>
          <OverflowFadeText className="text-caption font-medium">{folder}</OverflowFadeText>
        </div>
      )}
      {repos.length === 0 ? (
        <EmptyState
          icon={Files}
          title="Files"
          line="Add a local repository or folder in Work to browse its files here."
        />
      ) : (
        <div className="flex flex-col gap-1">
          <Text size="meta" tone="muted">
            Local projects
          </Text>
          {repos.map((repo) => (
            <NavRow
              key={repo.id}
              onClick={() =>
                requestWorkspace.run(scope, {
                  kind: "new",
                  folder: repo.path,
                  suggestedName: repo.name,
                })
              }
            >
              {repo.isGit ? <FolderGit2 /> : <FolderOpen />}
              <NavRowLabel>{repo.name}</NavRowLabel>
            </NavRow>
          ))}
        </div>
      )}
    </div>
  );
}

export function RightSidebarSourceControlPanel({
  scope,
  activeWorkspaceId,
}: {
  scope: string;
  activeWorkspaceId?: string;
}) {
  const reports = useCheckoutReports((state) => state.reports);
  const activeReport = useMemo(
    () =>
      [...reports.values()].find(
        (report) =>
          report.scope === scope &&
          (!activeWorkspaceId || report.workspaceId === activeWorkspaceId),
      ),
    [reports, scope, activeWorkspaceId],
  );

  if (!activeReport) {
    return (
      <div className="flex min-h-0 flex-1 flex-col p-3">
        <EmptyState
          icon={GitBranch}
          title="Source Control"
          line="Open a Git worktree to inspect its branch, diffs, and commit history."
        />
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 p-3">
      <div className="flex flex-col gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] p-2.5">
        <Text size="meta" tone="muted">
          Branch
        </Text>
        <OverflowFadeText className="text-body font-medium">
          {activeReport.branch || "Detached HEAD"}
        </OverflowFadeText>
        <OverflowFadeText className="text-meta text-[var(--fg-muted)]">
          {activeReport.path}
        </OverflowFadeText>
      </div>
      <Button
        variant="secondary"
        onClick={() => navigateRoute(workspacePath(null, activeReport.workspaceId))}
      >
        Open worktree
      </Button>
    </div>
  );
}

export function RightSidebarChecksPanel({
  scope,
  activeWorkspaceId,
}: {
  scope: string;
  activeWorkspaceId?: string;
}) {
  const reports = useCheckoutReports((state) => state.reports);
  const activeReport = useMemo(
    () =>
      [...reports.values()].find(
        (report) =>
          report.scope === scope &&
          (!activeWorkspaceId || report.workspaceId === activeWorkspaceId),
      ),
    [reports, scope, activeWorkspaceId],
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col p-3">
      <EmptyState
        icon={ShieldCheck}
        title="Checks"
        line={
          activeReport?.branch
            ? `No active CI checks reported for ${activeReport.branch}.`
            : "CI checks, test runs, and verification results for the active branch appear here."
        }
      />
    </div>
  );
}

export function RightSidebarTasksPanel({ scope }: { scope: string }) {
  const catalog = useWorkspaceCatalog(scope);
  const active = catalog.items.filter((item) => !item.archived);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" tone="muted">
          Workspaces ({active.length})
        </Text>
        <Button
          variant="quiet"
          size="sm"
          onClick={() => navigateRoute(globalPagePath("agent-tasks"))}
        >
          All tasks
        </Button>
      </div>
      {active.length === 0 ? (
        <EmptyState
          icon={CheckSquare}
          title="Tasks & Subagents"
          line="Active worktree tasks and running subagent threads appear here."
        />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto">
          {active.map((item) => (
            <NavRow key={item.id} onClick={() => navigateRoute(workspacePath(null, item.id))}>
              <NavRowLabel>{item.name}</NavRowLabel>
              <Badge>{item.status}</Badge>
            </NavRow>
          ))}
        </div>
      )}
    </div>
  );
}

export function RightSidebarActivityPanel({ scope }: { scope: string }) {
  const catalog = useWorkspaceCatalog(scope);
  const recent = useMemo(
    () =>
      [...catalog.items]
        .filter((item) => !item.archived)
        .sort((a, b) => (b.lastActivityAt ?? 0) - (a.lastActivityAt ?? 0))
        .slice(0, 12),
    [catalog.items],
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" tone="muted">
          Recent activity
        </Text>
        <Button variant="quiet" size="sm" onClick={() => navigateRoute(globalPagePath("activity"))}>
          Full feed
        </Button>
      </div>
      {recent.length === 0 ? (
        <EmptyState
          icon={Activity}
          title="Activity & Context"
          line="Recent agent actions, tool invocations, and context references appear here."
        />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto">
          {recent.map((item) => (
            <NavRow key={item.id} onClick={() => navigateRoute(workspacePath(null, item.id))}>
              <NavRowLabel>{item.name}</NavRowLabel>
            </NavRow>
          ))}
        </div>
      )}
    </div>
  );
}
