import { Archive, Copy, Plus, Settings2, Trash2 } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuCheckItem,
  ProfileCardGroup,
  ProfileCardName,
  MenuTrigger,
  createUiMemory,
  notify,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { tasksAPI } from "./tasks_api";
import { useTaskPeople } from "./TaskFace";
import type { SpaceProject } from "./task_types";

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

type Confirm = (options: {
  title: string;
  what: string;
  onConfirm?: () => void | Promise<void>;
}) => Promise<boolean>;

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
    openId,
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
  onConfirm,
}: {
  spaceId: string;
  scope: TaskScope;
  projects: SpaceProject[];
  onScope(scope: TaskScope): void;
  onNewProject?: () => void;
  onConfirm: Confirm;
}) {
  const { shown, openId, project } = openProject(spaceId, scope, projects);
  const people = useTaskPeople(spaceId);
  const me = useUserStore((state) => state.me?.id ?? "");
  const owner = project
    ? project.owner_user_id === me
      ? "you"
      : people.members.find((member) => member.user_id === project.owner_user_id)?.name
    : undefined;
  const failed = (fallback: string) => (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
  const pick = (id: string) => {
    openProjects.set(spaceId, () => id);
    onScope({ kind: "project", id });
  };
  const archive = (item: SpaceProject) =>
    void tasksAPI.updateProject(spaceId, item.id, { archived: true }).then(() => {
      notify({ message: `${item.name} archived` });
      if (openId === item.id) onScope({ kind: "home" });
    }, failed("The project couldn't be archived."));
  const remove = async (item: SpaceProject) => {
    const done = await onConfirm({
      title: `Delete ${item.name}?`,
      what: "The project, its tasks, artifacts, memory and agents go for good.",
      onConfirm: () => tasksAPI.deleteProject(spaceId, item.id),
    });
    if (done && openId === item.id) onScope({ kind: "home" });
  };
  return (
    <DropdownMenu>
      <MenuTrigger heading label="Pick a project" value={project?.name ?? "Projects"} />
      <DropdownMenuContent
        kind="card"
        side="bottom"
        align="start"
        className="max-w-[calc(100vw-var(--spacing)*4)]"
      >
        {project ? (
          <>
            <ProfileCardName name={project.name} line={owner ? `Owned by ${owner}` : undefined} />
            <ProfileCardGroup>
              <MenuItem
                icon={Settings2}
                label="Preferences"
                onSelect={() => onScope({ kind: "settings", id: project.id })}
              />
              <MenuItem
                icon={Copy}
                label="Copy key"
                onSelect={() => void navigator.clipboard.writeText(project.key)}
              />
            </ProfileCardGroup>
          </>
        ) : null}
        <ProfileCardGroup scroll>
          {shown.map((item) => (
            <MenuCheckItem
              key={item.id}
              checked={item.id === project?.id}
              closeOnSelect
              onSelect={() => pick(item.id)}
              label={item.name}
            />
          ))}
          {onNewProject ? (
            <MenuItem icon={Plus} label="New project" onSelect={onNewProject} />
          ) : null}
        </ProfileCardGroup>
        {project && project.can_manage ? (
          <ProfileCardGroup>
            <MenuItem icon={Archive} label="Archive project" onSelect={() => archive(project)} />
            <MenuItem
              icon={Trash2}
              label="Delete project"
              danger
              onSelect={() => void remove(project)}
            />
          </ProfileCardGroup>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
