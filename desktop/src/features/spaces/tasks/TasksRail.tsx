import { Plus } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  createUiMemory,
} from "@misty/ui";
import type { SpaceProject } from "@misty/work/tasks/task_types";

export type ProjectTool = "artifacts";

export type TaskScope =
  | { kind: "mine" }
  | { kind: "labels" }
  | { kind: "home" }
  | { kind: "project"; id: string }
  | { kind: "settings"; id: string }
  | { kind: "tool"; id: string; tool: ProjectTool };

export function scopeKey(scope: TaskScope) {
  return scope.kind === "project" || scope.kind === "settings" || scope.kind === "tool"
    ? scope.id
    : scope.kind;
}

const openProjects = createUiMemory<string>({
  scope: "projects-open",
  normalize: (stored) => (typeof stored === "string" ? stored : undefined),
});

export function rememberedProject(spaceId: string, projects: SpaceProject[]): string | undefined {
  const live = projects.filter((project) => !project.archived_at);
  const remembered = openProjects.get(spaceId);
  return live.find((project) => project.id === remembered)?.id ?? live[0]?.id;
}

function openProject(spaceId: string, scope: TaskScope, projects: SpaceProject[]) {
  const shown = projects.filter((project) => !project.archived_at);
  const openId = scopeKey(scope);
  return {
    shown,
    project:
      shown.find((item) => item.id === openId) ??
      shown.find((item) => item.id === rememberedProject(spaceId, projects)),
  };
}

export function ProjectPicker({
  spaceId,
  scope,
  projects,
  onScope,
  onNewProject,
}: {
  spaceId: string;
  scope: TaskScope;
  projects: SpaceProject[];
  onScope(scope: TaskScope): void;
  onNewProject?: () => void;
}) {
  const { shown, project } = openProject(spaceId, scope, projects);
  const pick = (id: string) => {
    openProjects.set(spaceId, () => id);
    onScope({ kind: "project", id });
  };
  if (!shown.length && !onNewProject) return null;
  return (
    <DropdownMenu>
      <MenuTrigger
        label="Pick a project"
        value={project?.name ?? "Select a project"}
        className="max-w-full font-semibold"
      />
      <DropdownMenuContent align="start">
        <MenuRadioGroup value={project?.id ?? ""} onValueChange={pick}>
          {shown.map((item) => (
            <MenuRadioItem key={item.id} value={item.id} label={item.name} />
          ))}
        </MenuRadioGroup>
        {onNewProject ? <MenuItem icon={Plus} label="New project" onSelect={onNewProject} /> : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
