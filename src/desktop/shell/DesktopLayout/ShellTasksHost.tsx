import { SpaceSwitcher } from "./SpaceSwitcher";
import { useNavigate } from "react-router-dom";
import type { WorkbenchItem } from "@misty/ui";
import {
  UnifiedTasksPage,
  WorkbenchAutomationsPage,
  WorkbenchThreadsPage,
} from "@/features/spaces";
import { pageContextKey, updatePageSpaceContext, usePageSpaceContext } from "./page_space_context";
import { globalPagePath, localPagePath, useNavigationOwner } from "./shell_modes";
import type { WorkspaceCatalog } from "./workbench/workspaces/catalog";

export function SpaceAutomations({
  spaceId,
  route,
  onEditingChange,
}: {
  spaceId: string;
  route: string;
  onEditingChange: (editing: boolean) => void;
}) {
  const navigate = useNavigate();
  const view = new URLSearchParams(route.split("?")[1]).get("view");
  const isGlobal = route.split(/[?#]/)[0] === globalPagePath("automations");
  return (
    <WorkbenchAutomationsPage
      spaceId={spaceId}
      mode={view === "workflows" || view === "runs" || view === "events" ? view : "schedules"}
      onModeChange={(next) => {
        const base = isGlobal
          ? globalPagePath("automations")
          : localPagePath(spaceId, "automations");
        navigate(base + (next === "schedules" ? "" : "?view=" + next));
      }}
      onEditingChange={onEditingChange}
    />
  );
}

export function SpaceThreadsPage({ spaceId, route }: { spaceId: string; route: string }) {
  const navigate = useNavigate();
  return (
    <WorkbenchThreadsPage spaceId={spaceId} route={route} onNavigate={(next) => navigate(next)} />
  );
}

export function ShellTasksHost({
  onExternalIssues,
  workspaceFor,
  startRepositoryWorkspace,
}: {
  scope: string;
  catalog: WorkspaceCatalog;
  onExternalIssues?(): void;
  startRepositoryWorkspace?: Parameters<typeof UnifiedTasksPage>[0]["startRepositoryWorkspace"];
  workspaceFor?(task: {
    id: string;
    projectId: string;
    key: string;
    title: string;
  }): WorkbenchItem["workspace"];
}) {
  const navigate = useNavigate();
  const { account, profile, windowId } = useNavigationOwner();
  const pageContext = usePageSpaceContext();
  const contextKey = account ? pageContextKey(account, profile, windowId) : "";

  // Agent board has been removed. Legacy saved "agents" context transparently falls back to "all".
  const effectiveContext =
    pageContext.tasksContext === "agents" ? "all" : pageContext.tasksContext || "all";

  const selectContext = (next: string) => {
    if (contextKey) updatePageSpaceContext(contextKey, { tasksContext: next });
  };

  return (
    <UnifiedTasksPage
      context={effectiveContext}
      spacePicker={
        <SpaceSwitcher
          isolated
          value={effectiveContext}
          onSelect={(id) => {
            if (id) selectContext(id);
          }}
          alternative={{
            label: "All Spaces & Issues/PRs",
            selected: effectiveContext === "all",
            onSelect: () => selectContext("all"),
          }}
        />
      }
      onOpenWork={() => navigate(globalPagePath("workbench"))}
      onExternalIssues={onExternalIssues}
      workspaceFor={workspaceFor}
      startRepositoryWorkspace={startRepositoryWorkspace}
    />
  );
}
