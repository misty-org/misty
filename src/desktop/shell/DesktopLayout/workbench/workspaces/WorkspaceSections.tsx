import { WorkspaceOrganization } from "./WorkspaceOrganization";
import { projectWorkspaceTree } from "./workspace_lineage";
import { copySessionId } from "./use_workspace_sessions";
import type { WorkspaceCardInfo } from "./workspace_cards";
import { canArchiveWorkspace } from "./files/workspace_drafts";
import {
  PanelRight,
  ListChecks,
  CircleDot,
  Archive,
  ArchiveRestore,
  Columns3,
  Ellipsis,
  Pencil,
  Plus,
  Search,
  SquareTerminal,
} from "lucide-react";
import {
  WorkspaceCardActions,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  MenuSubmenu,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  groupWorkspaceEntries,
  workspaceStatus,
  workspaceStatuses,
  type WorkbenchRow,
  type WorkbenchSection,
  type WorkspaceProject,
} from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { openWorkspaceRouteIn } from "@/desktop/shell/DesktopLayout/space_navigation";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import { OpenElsewhere } from "@/desktop/shell/DesktopLayout/workbench/ProjectRow";
import {
  requestWorkspace,
  toggleSleepingWorkspaces,
  reorderWorkspaceRows,
  setWorkspaceGrouping,
  updateLocalWorkspace,
  workspacePath,
  workspaceRouteId,
  type WorkspaceCatalog,
} from "./catalog";

export function workspaceSections(
  scope: string,
  spaceId: string | null,
  catalog: WorkspaceCatalog,
  projects: readonly WorkspaceProject[],
  current: WorkspaceView | undefined,
  onOpen: (view: WorkspaceView) => void,
  cards?: ReadonlyMap<string, WorkspaceCardInfo>,
): WorkbenchSection[] {
  const { items, groupBy } = catalog;
  const active = workspaceRouteId(current?.route);
  const tree = projectWorkspaceTree(catalog, active);
  const groups = groupWorkspaceEntries(tree.ordered, groupBy, projects);
  const archived = items.filter((entry) => entry.archived);
  const names = new Map(projects.map((project) => [project.id, project.name]));
  const tools = (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Workspace options">
            <Ellipsis />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <MenuItem
            label="Switch workspace"
            icon={Search}
            onSelect={() => requestWorkspace.run(scope, { kind: "switch" })}
          />
          <MenuItem
            icon={Columns3}
            label="Workspace board"
            onSelect={() => requestWorkspace.run(scope, { kind: "board" })}
          />
          <MenuItem
            icon={PanelRight}
            label="Workspace inspector"
            onSelect={() => requestWorkspace.run(scope, { kind: "inspector" })}
          />
          <MenuItem
            icon={CircleDot}
            label="Linear and Jira issues"
            onSelect={() => requestWorkspace.run(scope, { kind: "trackers" })}
          />
          <MenuItem
            icon={ListChecks}
            label="Review workspace cleanup"
            onSelect={() => requestWorkspace.run(scope, { kind: "maintenance" })}
          />
          <MenuItem
            label={catalog.showSleeping ? "Hide sleeping workspaces" : "Show sleeping workspaces"}
            onSelect={() => toggleSleepingWorkspaces(scope)}
          />
          <MenuSubmenu label="Group by">
            <MenuRadioGroup
              value={groupBy}
              onValueChange={(next) => {
                if (next === "none" || next === "project" || next === "workspace-status")
                  setWorkspaceGrouping(scope, next);
              }}
            >
              <MenuRadioItem value="none" label="None" />
              <MenuRadioItem value="project" label="Project" />
              <MenuRadioItem value="workspace-status" label="Workspace status" />
            </MenuRadioGroup>
          </MenuSubmenu>
          {!!archived.length && (
            <MenuSubmenu label="Restore workspace" icon={ArchiveRestore}>
              {archived.map((item) => (
                <MenuItem
                  key={item.id}
                  label={item.name}
                  onSelect={() => {
                    updateLocalWorkspace(scope, item.id, { archived: false });
                    revealDestination(workspacePath(spaceId, item.id), onOpen);
                  }}
                />
              ))}
            </MenuSubmenu>
          )}
        </DropdownMenuContent>
      </DropdownMenu>
      <IconButton
        label="New workspace"

        onClick={() => requestWorkspace.run(scope, { kind: "new" })}
      >
        <Plus />
      </IconButton>
    </>
  );
  if (!groups.length) return [{ id: "local-workspaces", title: "Workspaces", tools, rows: [] }];
  return groups.map(({ key, title, rows }, index) => ({
    id: "local-workspaces:" + key,
    title,
    tools: index === 0 ? tools : undefined,
    onReorder: (before, after) => reorderWorkspaceRows(scope, catalog, before, after),
    rows: rows.map((entry): WorkbenchRow => {
      const status = workspaceStatus(entry.status);
      const project = entry.projectId ? names.get(entry.projectId) : undefined;
      const card = cards?.get(entry.id);
      const row = tree.byId.get(entry.id)!;
      const parent = tree.byId.get(tree.lineage(entry.id)[0] ?? "");
      const count = tree.children.get(entry.id)?.length;
      const changeStatus = (value: string) => {
        const next = workspaceStatuses.find((item) => item.id === value);
        if (next && next.id !== entry.status)
          updateLocalWorkspace(scope, entry.id, { status: next.id, lastActivityAt: Date.now() });
      };
      const route = workspacePath(spaceId, entry.id);
      return {
        id: "local:" + entry.id,
        title: entry.name,
        detail: [card?.branch, project, status.label].filter(Boolean).join(", "),
        keywords: [
          status.label,
          project,
          card?.branch,
          ...(card?.sessions.flatMap((item) => [item.label, item.agent]) ?? []),
        ]
          .filter(Boolean)
          .join(" "),
        workspaceCard: {
          title: entry.name,
          parent: parent?.name,
          sleeping: row.sleeping,
          foldedCount: row.folded ? count : undefined,
          status: entry.status,
          project,
          branch: card?.branch,
          sessions: card?.sessions,
          onOpenSession: (id) => {
            const session = card?.sessions.find((item) => item.id === id);
            if (session) card?.reveal(session);
          },
          onCopySessionId: (id) => {
            const session = card?.sessions.find((item) => item.id === id);
            if (session) void copySessionId(session);
          },
          onStopSession: async (id) => {
            const session = card?.sessions.find((item) => item.id === id);
            if (!card || !session) throw new Error("The session has closed.");
            await card.stop(session);
            updateLocalWorkspace(scope, entry.id, { lastActivityAt: Date.now() });
          },
          onStatusChange: changeStatus,
        },
        icon: <status.icon />,
        current: active === entry.id,
        updatedAt: entry.lastActivityAt,
        onOpen: (event) => {
          if (event.ctrlKey || event.metaKey) openWorkspaceRouteIn(route, "tab", onOpen);
          else revealDestination(route, onOpen);
        },
        actions: () => (
          <>
            <MenuItem
              label="Edit workspace"
              icon={Pencil}
              onSelect={() => requestWorkspace.run(scope, { kind: "edit", id: entry.id })}
            />
            <WorkspaceOrganization scope={scope} tree={tree} row={row} active={active} />
            <MenuSubmenu label="Status" icon={status.icon}>
              <MenuRadioGroup value={entry.status} onValueChange={changeStatus}>
                {workspaceStatuses.map((item) => (
                  <MenuRadioItem
                    key={item.id}
                    value={item.id}
                    icon={item.icon}
                    label={item.label}
                  />
                ))}
              </MenuRadioGroup>
            </MenuSubmenu>
            {!!card?.sessions.length && (
              <MenuSubmenu label="Terminals" icon={SquareTerminal}>
                {card.sessions.map((session) => (
                  <MenuItem
                    key={session.id}
                    label={session.label}
                    onSelect={() => card.reveal(session)}
                  />
                ))}
              </MenuSubmenu>
            )}
            {card && (
              <WorkspaceCardActions
                linked={!!card.path}
                branch={card.branch === "Detached HEAD" ? undefined : card.branch}
                onAction={(action) =>
                  requestWorkspace.run(scope, {
                    kind: "card",
                    action,
                    id: entry.id,
                    path: card.path,
                  })
                }
              />
            )}
            <OpenElsewhere route={route} onOpen={onOpen} />
            <MenuSeparator />
            <MenuItem
              label="Archive workspace"
              icon={Archive}
              onSelect={() => {
                if (canArchiveWorkspace(scope, entry.id))
                  updateLocalWorkspace(scope, entry.id, { archived: true });
              }}
            />
          </>
        ),
      };
    }),
  }));
}
