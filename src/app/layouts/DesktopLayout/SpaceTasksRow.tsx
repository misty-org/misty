import { spaceIcons } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { spaceTasksPath } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { SidebarRow } from "./SidebarRow";
import { openWorkspaceRoute } from "./space_navigation";

const ProjectsIcon = spaceIcons.projects;

export function SpaceTasksRow({
  spaceId,
  route,
  onOpen,
}: {
  spaceId: string;
  route: string;
  onOpen(view: WorkspaceView): void;
}) {
  const target = spaceTasksPath(spaceId);
  const openTasks = () => openWorkspaceRoute(target, onOpen);
  useShortcutHandler("space.open_tasks", openTasks);
  return (
    <SidebarRow
      current={route.split("?")[0] === target}
      icon={<ProjectsIcon aria-hidden="true" />}
      label="Projects"
      command="space.open_tasks"
      onOpen={openTasks}
    />
  );
}
