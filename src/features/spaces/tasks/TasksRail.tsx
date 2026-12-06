import { Archive, BookOpen, CircleDashed, Copy, GitBranch, ListTodo, Plus, Settings2, Tag, Trash2 } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  LetterTile,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  NavBranch,
  NavList,
  NavRow,
  OverflowFadeText,
  createUiMemory,
  notify,
  projectIcons,
  spaceIcons,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { projectAgents } from "./project_ports";
import { ProjectPresenceMark } from "./ProjectPresence";
import type { SpaceProject } from "./task_types";


export type ProjectTool = "branches" | "artifacts" | "memory" | "shared";

export type TaskScope =
  | { kind: "mine" }
  | { kind: "labels" }
  | { kind: "home" }
  | { kind: "project"; id: string }
  | { kind: "settings"; id: string }
  | { kind: "tool"; id: string; tool: ProjectTool };

export function scopeKey(scope: TaskScope) {
  return scope.kind === "project" || scope.kind === "settings" || scope.kind === "tool" ? scope.id : scope.kind;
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
  return (
    live.find((project) => project.id === remembered)?.id ??
    live.find((project) => project.is_default)?.id ??
    live[0]?.id
  );
}

export function TasksRail({
  spaceId,
  scope,
  projects,
  onScope,
  onNewProject,
  onConfirm,
  icons,
  view,
  onView,
}: {
  view: "tasks" | "backlog";
  onView(view: "tasks" | "backlog"): void;
  spaceId: string;
  icons: Record<string, string>;
  scope: TaskScope;
  projects: SpaceProject[];
  onScope(scope: TaskScope): void;
  onNewProject(): void;
  onConfirm: Confirm;
}) {
  const shown = projects.filter((project) => !project.archived_at);
  const openId = scopeKey(scope);
  const project = shown.find((item) => item.id === openId) ?? shown.find((item) => item.id === rememberedProject(spaceId, projects));
  const Agents = projectAgents.maybe();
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
  const remove = (item: SpaceProject) =>
    void onConfirm({
      title: `Delete ${item.name}?`,
      what: "The project, its repository, its tasks, artifacts, memory and agents go for good.",
      onConfirm: async () => {
        await tasksAPI.deleteProject(spaceId, item.id);
        if (openId === item.id) onScope({ kind: "home" });
      },
    });
  const tool = scope.kind === "tool" ? scope.tool : null;
  return (
    <nav aria-label="Project" className="grid size-full content-start gap-3 overflow-y-auto px-3 py-4">
      <DropdownMenu>
        <MenuTrigger heading label="Pick a project" value={project?.name ?? "Projects"} mark={project ? glyphOf(project) : undefined} />
        <DropdownMenuContent align="start">
          <MenuRadioGroup value={project?.id ?? ""} onValueChange={pick}>
            {shown.map((item) => (
              <MenuRadioItem key={item.id} value={item.id} label={item.name} />
            ))}
          </MenuRadioGroup>
          <MenuSeparator />
          <MenuItem icon={Plus} label="New project" onSelect={onNewProject} />
          {project ? (
            <>
              <MenuItem icon={Settings2} label="Project settings" onSelect={() => onScope({ kind: "settings", id: project.id })} />
              <MenuItem icon={Tag} label="Labels" onSelect={() => onScope({ kind: "labels" })} />
              <MenuItem icon={Copy} label="Copy key" onSelect={() => void navigator.clipboard.writeText(project.key)} />
              {project.can_manage && !project.is_default ? (
                <>
                  <MenuSeparator />
                  <MenuItem icon={Archive} label="Archive project" onSelect={() => archive(project)} />
                  <MenuItem icon={Trash2} label="Delete project" danger onSelect={() => remove(project)} />
                </>
              ) : null}
            </>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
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
          <NavBranch>
            <NavRow
              nested
              current={scope.kind === "project" && view === "backlog"}
              onClick={() => {
                onView("backlog");
                onScope({ kind: "project", id: project.id });
              }}
            >
              <CircleDashed />
              <OverflowFadeText>Backlog</OverflowFadeText>
            </NavRow>
          </NavBranch>
          <NavRow current={tool === "branches"} onClick={() => onScope({ kind: "tool", id: project.id, tool: "branches" })}>
            <GitBranch />
            <OverflowFadeText>Branches</OverflowFadeText>
            <span className="flex-1" />
            <ProjectPresenceMark projectId={project.id} />
          </NavRow>
          <NavRow current={tool === "artifacts"} onClick={() => onScope({ kind: "tool", id: project.id, tool: "artifacts" })}>
            <spaceIcons.artifacts />
            <OverflowFadeText>Artifacts</OverflowFadeText>
          </NavRow>
          <NavRow current={tool === "memory"} onClick={() => onScope({ kind: "tool", id: project.id, tool: "memory" })}>
            <BookOpen />
            <OverflowFadeText>Memory</OverflowFadeText>
          </NavRow>
          <NavRow current={tool === "shared"} onClick={() => onScope({ kind: "tool", id: project.id, tool: "shared" })}>
            <spaceIcons.chat />
            <OverflowFadeText>Shared chats</OverflowFadeText>
          </NavRow>
        </NavList>
      ) : null}
      {project && Agents ? <Agents spaceId={spaceId} projectId={project.id} /> : null}
    </nav>
  );
}
