import {
  Archive,
  ArchiveRestore,
  Copy,
  Link2,
  MessageSquareText,
  Star,
  StarOff,
  Trash2,
} from "lucide-react";
import {
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  PriorityMark,
  TaskStatusMark,
  notify,
} from "@misty/ui";
import type { ProjectChange, SpaceProject } from "@misty/work/tasks/project_types";
import { projectLink } from "@misty/work/tasks/task_copy";
import { projectStatusMarks } from "@misty/work/tasks/project_words";
import { failed } from "@/features/spaces/tasks/task_errors";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { projectSubjectOptions } from "@/features/spaces/tasks/WorkOptions";
import { projectFrom } from "./ProjectFacts";

/** Changes a project, and can take it back. */
export const changeProject = (
  s: TasksPageState,
  a: TaskPageActions,
  project: SpaceProject,
  change: ProjectChange,
  words?: string,
) =>
  void s.work.changeProject(project, change).then(
    (saved) => {
      if (!words) return;
      const back = Object.fromEntries(
        Object.keys(change).map((key) => [key, project[key as keyof SpaceProject] ?? ""]),
      ) as ProjectChange;
      a.did(words, () => s.work.changeProject(saved, back));
    },
    () => undefined,
  );

/** What can be done with a project, wherever it is listed. */
export function ProjectMenuItems({
  s,
  a,
  project,
  onUpdate,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  project: SpaceProject;
  /** Writes an update, where the page has room for it. */
  onUpdate?(): void;
}) {
  const from = projectFrom(s);
  const starred = s.work.isFavorite("project", project.id);
  const archived = Boolean(project.archived_at);
  const archive = (on: boolean) =>
    void tasksAPI.updateProject(s.place, project.id, { archived: on }).then((saved) => {
      s.work.placeProject(saved);
      notify({
        message: `${on ? "Archived" : "Restored"} ${project.name}`,
        action: { label: "Undo", onSelect: () => archive(!on) },
      });
    }, failed("The project couldn't be changed."));
  const remove = () =>
    void s.confirm({
      title: `Delete ${project.name}?`,
      what: "The project and its updates go for good. Its tasks stay.",
      onConfirm: async () => {
        await tasksAPI.deleteProject(s.place, project.id);
        s.work.reload(["projects", "updates", "favorites"]);
        if (s.scope.kind === "project" && s.scope.id === project.id) s.go({ kind: "projects" });
      },
    });
  return (
    <>
      <MenuSubmenu
        icon={<TaskStatusMark status={projectStatusMarks[project.status]} bare />}
        label="Status"
      >
        <MenuRadioGroup
          value={project.status}
          onValueChange={(status) =>
            changeProject(s, a, project, { status: status as SpaceProject["status"] })
          }
        >
          {projectSubjectOptions("status", from).map((option) => (
            <MenuRadioItem key={option.value} {...option} />
          ))}
        </MenuRadioGroup>
      </MenuSubmenu>
      <MenuSubmenu icon={<PriorityMark priority={project.priority} bare />} label="Priority">
        <MenuRadioGroup
          value={project.priority}
          onValueChange={(priority) =>
            changeProject(s, a, project, { priority: priority as SpaceProject["priority"] })
          }
        >
          {projectSubjectOptions("priority", from).map((option) => (
            <MenuRadioItem key={option.value} {...option} />
          ))}
        </MenuRadioGroup>
      </MenuSubmenu>
      <MenuSeparator />
      {onUpdate ? (
        <MenuItem icon={MessageSquareText} label="Write update" onSelect={onUpdate} />
      ) : null}
      <MenuItem
        icon={starred ? StarOff : Star}
        label={starred ? "Remove from favorites" : "Add to favorites"}
        onSelect={() => s.work.toggleFavorite("project", project.id)}
      />
      <MenuItem
        icon={Link2}
        label="Copy link"
        onSelect={() => a.copy(projectLink(project), "Link")}
      />
      <MenuItem icon={Copy} label="Copy name" onSelect={() => a.copy(project.name, "Name")} />
      <MenuSeparator />
      <MenuItem
        icon={archived ? ArchiveRestore : Archive}
        label={archived ? "Restore" : "Archive"}
        onSelect={() => archive(!archived)}
      />
      {project.can_manage ? (
        <MenuItem icon={Trash2} label="Delete" danger onSelect={remove} />
      ) : null}
    </>
  );
}
