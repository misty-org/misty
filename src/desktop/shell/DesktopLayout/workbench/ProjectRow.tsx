import {
  Columns2,
  FolderGit2,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  CircleDot,
  FileDiff,
  Settings2,
  SquarePlus,
} from "lucide-react";
import { MenuItem, type WorkbenchRow } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { spaceTasksPath, type SpaceProject } from "@/features/spaces";
import {
  openSidebarRoute,
  openWorkspaceRouteIn,
} from "@/desktop/shell/DesktopLayout/space_navigation";
import type { LinkedRepository } from "./worktrees";
import type { ProjectControls } from "./ProjectCheckout";
type Open = (view: WorkspaceView) => void;
export function OpenElsewhere({ route, onOpen }: { route: string; onOpen: Open }) {
  return (
    <>
      <MenuItem
        icon={SquarePlus}
        label="Open in new tab"
        onSelect={() => openWorkspaceRouteIn(route, "tab", onOpen)}
      />
      <MenuItem
        icon={Columns2}
        label="Split right"
        onSelect={() => openWorkspaceRouteIn(route, "right", onOpen)}
      />
    </>
  );
}

export function destination(spaceId: string, project: string, surface = "tasks") {
  return spaceTasksPath(spaceId, new URLSearchParams({ project, surface }));
}

const repositoryViews = [
  ["diffs", "Changes", FileDiff],
  ["commits", "Commits", GitCommitHorizontal],
  ["issues", "Issues", CircleDot],
  ["prs", "Pull requests", GitPullRequest],
] as const;

export function projectRow(
  project: SpaceProject,
  linked: LinkedRepository | undefined,
  onOpen: Open,
  onAdd: (repo: LinkedRepository) => void,
  controls: ProjectControls,
): WorkbenchRow {
  const route = destination(project.space_id, project.id);
  return {
    id: "project:" + project.id,
    title: project.name,
    icon: <FolderGit2 />,
    projectPin: controls.pin,
    detail: project.key,
    keywords: [project.description, project.repository_default_branch].join(" "),
    updatedAt: Date.parse(project.updated_at),
    onOpen: (event) => openSidebarRoute(route, onOpen, event),
    actions: () => (
      <>
        <OpenElsewhere route={route} onOpen={onOpen} />
        {controls.actions}
        {(linked || project.repository_url) &&
          repositoryViews.map(([id, title, icon]) => (
            <MenuItem
              key={id}
              icon={icon}
              label={title}
              onSelect={() =>
                openSidebarRoute(destination(project.space_id, project.id, id), onOpen)
              }
            />
          ))}
        {linked && (
          <MenuItem icon={GitBranch} label="New worktree" onSelect={() => onAdd(linked)} />
        )}
        {project.can_manage && (
          <MenuItem
            icon={Settings2}
            label="Project settings"
            onSelect={() =>
              openSidebarRoute(destination(project.space_id, project.id, "settings"), onOpen)
            }
          />
        )}
      </>
    ),
  };
}
