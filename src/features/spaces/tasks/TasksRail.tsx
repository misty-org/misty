import { useState } from "react";
import {
  Archive,
  BookOpen,
  CalendarClock,
  Copy,
  Layers,
  ListTodo,
  PanelLeftClose,
  Plus,
  Settings2,
  Tag,
  Trash2,
} from "lucide-react";
import {
  Dialog,
  DropdownMenu,
  FramedBar,
  IconButton,
  DropdownMenuContent,
  LetterTile,
  MenuItem,
  MenuCheckItem,
  ProfileCardGroup,
  ProfileCardName,
  MenuTrigger,
  NavList,
  NavRow,
  OverflowFadeText,
  createUiMemory,
  notify,
  projectIcons,
  spaceIcons,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { tasksAPI } from "./tasks_api";
import { projectMemory } from "./project_ports";
import { useTaskPeople } from "./TaskFace";
import type { SpaceProject } from "./task_types";
import type { View } from "./use_tasks_page_state";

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
  onHide,
  icons,
}: {
  spaceId: string;
  icons: Record<string, string>;
  scope: TaskScope;
  projects: SpaceProject[];
  onScope(scope: TaskScope): void;
  onNewProject?: () => void;
  onConfirm: Confirm;
  onHide?: () => void;
}) {
  const { shown, openId, project } = openProject(spaceId, scope, projects);
  const Memory = projectMemory.maybe();
  const [memoryOpen, setMemoryOpen] = useState(false);
  const people = useTaskPeople(spaceId);
  const me = useUserStore((state) => state.me?.id ?? "");
  const owner = project
    ? project.owner_user_id === me
      ? "you"
      : people.members.find((member) => member.user_id === project.owner_user_id)?.name
    : undefined;
  const glyphOf = (item: SpaceProject) => {
    const Glyph = icons[item.id] ? projectIcons[icons[item.id]] : undefined;
    return Glyph ? <Glyph /> : <LetterTile name={item.name} size="glyph" />;
  };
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
    <FramedBar
      start={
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
                <ProfileCardName
                  name={project.name}
                  line={owner ? `Owned by ${owner}` : undefined}
                />
                <ProfileCardGroup>
                  <MenuItem
                    icon={Settings2}
                    label="Preferences"
                    onSelect={() => onScope({ kind: "settings", id: project.id })}
                  />
                  {Memory ? (
                    <MenuItem icon={BookOpen} label="Memory" onSelect={() => setMemoryOpen(true)} />
                  ) : null}
                  <MenuItem
                    icon={Tag}
                    label="Labels"
                    onSelect={() => onScope({ kind: "labels" })}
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
                <MenuItem
                  icon={Archive}
                  label="Archive project"
                  onSelect={() => archive(project)}
                />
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
      }
    >
      {onHide ? (
        <IconButton label="Hide rail" onClick={onHide}>
          <PanelLeftClose />
        </IconButton>
      ) : null}
      {project && Memory ? (
        <Dialog open={memoryOpen} onOpenChange={setMemoryOpen}>
          {memoryOpen ? (
            <Memory
              key={project.id}
              spaceId={spaceId}
              projectId={project.id}
              name={project.name}
              mark={glyphOf(project)}
            />
          ) : null}
        </Dialog>
      ) : null}
    </FramedBar>
  );
}

export function TasksRail({
  spaceId,
  scope,
  projects,
  onScope,
  view,
  onView,
}: {
  view: View;
  onView(view: View): void;
  spaceId: string;
  scope: TaskScope;
  projects: SpaceProject[];
  onScope(scope: TaskScope): void;
}) {
  const { project } = openProject(spaceId, scope, projects);
  const tool = scope.kind === "tool" ? scope.tool : null;
  return (
    <nav
      aria-label="Project"
      className="grid size-full content-start gap-3 overflow-y-auto px-3 pt-0 pb-3"
    >
      {project ? (
        <NavList>
          <NavRow
            current={scope.kind === "project" && view === "tasks"}
            onClick={() => {
              onView("tasks");
              onScope({ kind: "project", id: project.id });
            }}
          >
            <ListTodo />
            <OverflowFadeText>Tasks</OverflowFadeText>
          </NavRow>
          <NavRow
            current={scope.kind === "project" && view === "backlog"}
            onClick={() => {
              onView("backlog");
              onScope({ kind: "project", id: project.id });
            }}
          >
            <Layers />
            <OverflowFadeText>Backlog</OverflowFadeText>
          </NavRow>
          <NavRow
            current={scope.kind === "project" && view === "schedule"}
            onClick={() => {
              onView("schedule");
              onScope({ kind: "project", id: project.id });
            }}
          >
            <CalendarClock />
            <OverflowFadeText>Schedule</OverflowFadeText>
          </NavRow>
          <NavRow
            current={tool === "artifacts"}
            onClick={() => onScope({ kind: "tool", id: project.id, tool: "artifacts" })}
          >
            <spaceIcons.artifacts />
            <OverflowFadeText>Artifacts</OverflowFadeText>
          </NavRow>
        </NavList>
      ) : null}
    </nav>
  );
}
