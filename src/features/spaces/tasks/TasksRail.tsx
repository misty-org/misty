import {
  Archive,
  ArrowRightLeft,
  CircleDashed,
  CircleUserRound,
  Copy,
  GitBranch,
  House,
  ListTodo,
  Plus,
  Settings2,
  Tag,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  LetterTile,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavBranch,
  NavList,
  NavRow,
  OverflowFadeText,
  RingMeter,
  RowActions,
  RowTools,
  SectionHeading,
  notify,
  projectIcons,
  createUiMemory,
  usePointerReorder,
} from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject } from "./task_types";

const railFolds = createUiMemory<boolean>({
  scope: "tasks-rail-projects",
  normalize: (stored) => (typeof stored === "boolean" ? stored : undefined),
});

export type TaskScope =
  | { kind: "mine" }
  | { kind: "labels" }
  | { kind: "home" }
  | { kind: "project"; id: string }
  | { kind: "settings"; id: string };

export function scopeKey(scope: TaskScope) {
  return scope.kind === "project" || scope.kind === "settings" ? scope.id : scope.kind;
}

type Confirm = (options: {
  title: string;
  what: string;
  onConfirm?: () => void | Promise<void>;
}) => Promise<boolean>;

function LinkRepositoryDialog({
  spaceId,
  project,
  onClose,
}: {
  spaceId: string;
  project: SpaceProject;
  onClose(): void;
}) {
  const [repo, setRepo] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    const value = repo
      .trim()
      .replace(/^https?:\/\/github\.com\//i, "")
      .replace(/\.git$/i, "")
      .replace(/\/+$/, "");
    if (!/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(value)) {
      setError("Write it as owner/name, such as misty-org/misty.");
      return;
    }
    setBusy(true);
    setError("");
    try {
      await tasksAPI.updateProject(spaceId, project.id, {
        github_repo: value,
        revision: project.revision,
      });
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The repository couldn't be linked.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{`Link a repository to ${project.name}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="GitHub repository" error={error || undefined}>
            <Input
              autoFocus
              value={repo}
              placeholder="owner/name"
              onChange={(event) => setRepo(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void save();
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!repo.trim() || busy} onClick={() => void save()}>
            Link repository
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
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
  const [linking, setLinking] = useState<SpaceProject | null>(null);
  const [order, setOrder] = useState<string[] | null>(null);
  const projectsOpen = railFolds.useEntry(spaceId) ?? true;
  useEffect(() => setOrder(null), [projects]);
  const otherSpaces = useSpacesStore((state) => state.spaces).filter((item) => item.id !== spaceId);
  const setupIcon = (project: SpaceProject) => {
    const Glyph = icons[project.id] ? projectIcons[icons[project.id]] : undefined;
    return Glyph ? <Glyph /> : <LetterTile name={project.name} size="glyph" />;
  };
  const shown = projects.filter((project) => !project.archived_at);
  const live = order ? [...shown].sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id)) : shown;
  const saveOrder = (ids: string[]) => {
    setOrder(ids);
    void tasksAPI.reorderProjects(spaceId, ids).catch((error: unknown) => {
      setOrder(null);
      failed("The projects couldn't be reordered.")(error);
    });
  };
  const reorder = usePointerReorder({
    scope: `task-projects-${spaceId}`,
    axis: "y",
    getDrag: (id) => {
      const project = live.find((item) => item.id === id);
      return project ? { id, label: project.name } : null;
    },
    onDrop: (drag, targetId, after) => {
      if (!targetId || targetId === drag.id) return;
      const ids = live.map((item) => item.id).filter((id) => id !== drag.id);
      const at = ids.indexOf(targetId) + (after ? 1 : 0);
      ids.splice(at, 0, drag.id);
      saveOrder(ids);
    },
    onKeyboardMove: (id, direction) => {
      const ids = live.map((item) => item.id);
      const at = ids.indexOf(id);
      const to = at + direction;
      if (at < 0 || to < 0 || to >= ids.length) return;
      ids.splice(at, 1);
      ids.splice(to, 0, id);
      saveOrder(ids);
    },
  });
  const moveTo = (project: SpaceProject, targetSpaceId: string, targetName: string) =>
    void tasksAPI.moveProject(spaceId, project.id, targetSpaceId).then(() => {
      notify({ message: `${project.name} moved to ${targetName}` });
      if (scopeKey(scope) === project.id) onScope({ kind: "home" });
    }, failed("The project couldn't be moved."));
  const failed = (fallback: string) => (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
  const archive = (project: SpaceProject) =>
    void tasksAPI.updateProject(spaceId, project.id, { archived: true }).then(() => {
      notify({ message: `${project.name} archived` });
      if (scopeKey(scope) === project.id) onScope({ kind: "home" });
    }, failed("The project couldn't be archived."));
  const remove = (project: SpaceProject) =>
    void onConfirm({
      title: `Delete ${project.name}?`,
      what: "The project and every task in it go for good.",
      onConfirm: async () => {
        await tasksAPI.deleteProject(spaceId, project.id);
        if (scopeKey(scope) === project.id) onScope({ kind: "home" });
      },
    });
  return (
    <nav
      aria-label="Projects"
      className="grid size-full content-start gap-3 overflow-y-auto px-3 py-4"
    >
      <NavList>
        <NavRow current={scope.kind === "home"} onClick={() => onScope({ kind: "home" })}>
          <House />
          <OverflowFadeText>Home</OverflowFadeText>
        </NavRow>
        <NavRow current={scope.kind === "mine"} onClick={() => onScope({ kind: "mine" })}>
          <CircleUserRound />
          <OverflowFadeText>My tasks</OverflowFadeText>
        </NavRow>
        <NavRow current={scope.kind === "labels"} onClick={() => onScope({ kind: "labels" })}>
          <Tag />
          <OverflowFadeText>Labels</OverflowFadeText>
        </NavRow>
      </NavList>
      <div className="flex flex-col">
        <SectionHeading
          title="Projects"
          strong
          open={projectsOpen}
          onOpenChange={(next) => railFolds.set(spaceId, () => next)}
          action={{ label: "New project", icon: Plus, onSelect: onNewProject }}
        />
        <div ref={reorder.ref} {...listPropsOf(reorder)} hidden={!projectsOpen}>
          <NavList>
            {live.map((project) => {
              const share = project.task_count ? project.done_count / project.task_count : 0;
              return (
                <div key={project.id} data-reorder-item={project.id} data-reorder-handle>
                  <div className="group/row relative">
                    <NavRow
                      current={scopeKey(scope) === project.id && scope.kind === "settings"}
                      onClick={() => onScope({ kind: "project", id: project.id })}
                    >
                      {setupIcon(project)}
                      <OverflowFadeText className="flex-1">{project.name}</OverflowFadeText>
                      <RingMeter value={project.task_count ? share : undefined} high={0.75} />
                    </NavRow>
                    <span data-reorder-ignore="" className="contents">
                      <RowTools reveal="cover">
                        <RowActions label={`Actions for ${project.name}`}>
                          <MenuItem
                            icon={Settings2}
                            label="Project settings"
                            onSelect={() => onScope({ kind: "settings", id: project.id })}
                          />
                          <MenuItem
                            icon={Copy}
                            label="Copy key"
                            onSelect={() => void navigator.clipboard.writeText(project.key)}
                          />
                          {!project.github_repo && project.can_manage ? (
                            <MenuItem
                              icon={GitBranch}
                              label="Link repository"
                              onSelect={() => setLinking(project)}
                            />
                          ) : null}
                          {project.can_manage && otherSpaces.length ? (
                            <MenuSubmenu icon={ArrowRightLeft} label="Move to Space">
                              {otherSpaces.map((target) => {
                                const name = target.is_default ? "Personal" : target.name;
                                return (
                                  <MenuItem
                                    key={target.id}
                                    label={name}
                                    onSelect={() =>
                                      void onConfirm({
                                        title: `Move ${project.name} to ${name}?`,
                                        what: "Its tasks go with it. People and agents who aren't in that Space come off them.",
                                        onConfirm: () => moveTo(project, target.id, name),
                                      })
                                    }
                                  />
                                );
                              })}
                            </MenuSubmenu>
                          ) : null}
                          {project.can_manage ? (
                            <>
                              <MenuSeparator />
                              <MenuItem
                                icon={Archive}
                                label="Archive project"
                                onSelect={() => archive(project)}
                              />
                              <MenuItem
                                icon={Trash2}
                                label="Delete project"
                                danger
                                onSelect={() => remove(project)}
                              />
                            </>
                          ) : null}
                        </RowActions>
                      </RowTools>
                    </span>
                  </div>
                  {scopeKey(scope) === project.id ? (
                    <NavBranch data-reorder-ignore="">
                      <NavRow
                        nested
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
                  ) : null}
                </div>
              );
            })}
          </NavList>
        </div>
      </div>
      {linking ? (
        <LinkRepositoryDialog
          spaceId={spaceId}
          project={linking}
          onClose={() => setLinking(null)}
        />
      ) : null}
    </nav>
  );
}

function listPropsOf(reorder: ReturnType<typeof usePointerReorder>) {
  const { ref: _ref, ...rest } = reorder;
  return rest;
}
