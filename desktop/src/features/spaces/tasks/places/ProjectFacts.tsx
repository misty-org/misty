import { useState, type ReactElement } from "react";
import { CalendarDays, CalendarRange, FolderGit2, Users } from "lucide-react";
import {
  Button,
  FieldError,
  Input,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  PriorityMark,
  SearchablePicker,
  TaskStatusMark,
  taskPriorityName,
  type ButtonIcon,
} from "@misty-ui/desktop";
import type { ProjectChange, ProjectStatus, SpaceProject } from "@misty/core/tasks/projectTypes";
import { projectStatusMarks, projectStatusNames } from "@misty/core/tasks/projectWords";
import { plainDay } from "@misty/core/tasks/taskDates";
import { shortRepoName, typedRepository } from "@misty/core/tasks/teamSource";
import type { SpaceTeam, TaskPriority, TeamSetup } from "@misty/core/tasks/taskTypes";
import { ManyPicker } from "@features/spaces/tasks/ManyPicker";
import { TaskPersonFace, type TaskPeople } from "@features/spaces/tasks/TaskFace";
import { TaskDatePicker } from "@features/spaces/tasks/TaskPickers";
import { TeamMark } from "@features/spaces/tasks/ToneIcon";
import type { TasksPageState } from "@features/spaces/tasks/useTasksPageState";
import { projectSubjectOptions } from "@features/spaces/tasks/WorkOptions";

export type ProjectField =
  | "status"
  | "priority"
  | "lead"
  | "members"
  | "teams"
  | "repository"
  | "start"
  | "target";

/** The facts of a project, saved already or still being made. */
export type ProjectFactsOf = Pick<
  SpaceProject,
  | "status"
  | "priority"
  | "lead_user_id"
  | "member_ids"
  | "team_ids"
  | "repository_url"
  | "repository_default_branch"
  | "start_on"
  | "target_on"
>;

export interface ProjectFact {
  field: ProjectField;
  label: string;
  icon: ButtonIcon;
  value: string;
  /** Nothing is set, so the words ask for it. */
  empty: boolean;
}

export interface ProjectFrom {
  teams: readonly SpaceTeam[];
  people: TaskPeople;
  setups: readonly TeamSetup[];
}
export const projectFrom = (s: TasksPageState): ProjectFrom => ({
  teams: s.teams,
  people: s.people.of(s.place),
  setups: s.data.setups,
});

const several = (names: string[], one: string) =>
  names.length === 1 ? names[0]! : `${names.length} ${one}`;

/** One fact of a project and how it is changed. What it looks like is up to `button`. */
export function ProjectFactPicker({
  field,
  project,
  from,
  onChange,
  button,
}: {
  field: ProjectField;
  project: ProjectFactsOf;
  from: ProjectFrom;
  onChange(change: ProjectChange): void;
  button(fact: ProjectFact): ReactElement;
}) {
  const { people } = from;
  const nameOf = (id: string) =>
    people.members.find((member) => member.user_id === id)?.name ?? "Someone";
  switch (field) {
    case "status":
      return (
        <SearchablePicker
          label="Status"
          value={project.status}
          options={projectSubjectOptions("status", from)}
          searchLabel="Change status…"
          emptyLabel="No status matches"
          onPick={(status) => onChange({ status: status as ProjectStatus })}
          trigger={button({
            field,
            label: "Status",
            icon: <TaskStatusMark status={projectStatusMarks[project.status]} bare />,
            value: projectStatusNames[project.status],
            empty: false,
          })}
        />
      );
    case "priority":
      return (
        <SearchablePicker
          label="Priority"
          value={project.priority}
          options={projectSubjectOptions("priority", from)}
          searchLabel="Change priority…"
          emptyLabel="No priority matches"
          onPick={(priority) => onChange({ priority: priority as TaskPriority })}
          trigger={button({
            field,
            label: "Priority",
            icon: <PriorityMark priority={project.priority} bare />,
            value:
              project.priority === "none" ? "Set priority" : taskPriorityName(project.priority),
            empty: project.priority === "none",
          })}
        />
      );
    case "lead":
      return (
        <SearchablePicker
          label="Lead"
          value={project.lead_user_id ?? "none"}
          options={projectSubjectOptions("lead", from)}
          searchLabel="Set lead…"
          emptyLabel="Nobody matches"
          onPick={(lead) => onChange({ lead_user_id: lead === "none" ? "" : lead })}
          trigger={button({
            field,
            label: "Lead",
            icon: <TaskPersonFace userId={project.lead_user_id} people={people} size="glyph" />,
            value: project.lead_user_id ? nameOf(project.lead_user_id) : "Set lead",
            empty: !project.lead_user_id,
          })}
        />
      );
    case "members":
      return (
        <ManyPicker
          label="Members"
          picked={project.member_ids}
          options={people.members.map((member) => ({
            value: member.user_id,
            label: member.name,
            icon: <TaskPersonFace userId={member.user_id} people={people} size="glyph" />,
          }))}
          searchLabel="Change members…"
          emptyLabel="Nobody matches"
          onChange={(member_ids) => onChange({ member_ids })}
          trigger={button({
            field,
            label: "Members",
            icon: Users,
            value: project.member_ids.length
              ? several(project.member_ids.map(nameOf), "members")
              : "Add members",
            empty: !project.member_ids.length,
          })}
        />
      );
    case "teams": {
      const teams = from.teams.filter((team) => project.team_ids.includes(team.id));
      return (
        <ManyPicker
          label="Teams"
          picked={project.team_ids}
          least={1}
          options={projectSubjectOptions("team", from)}
          searchLabel="Change teams…"
          emptyLabel="No teams match"
          onChange={(team_ids) => onChange({ team_ids })}
          trigger={button({
            field,
            label: "Teams",
            icon: <TeamMark setups={from.setups} teamId={project.team_ids[0] ?? ""} />,
            value: teams.length
              ? several(
                  teams.map((team) => team.name),
                  "teams",
                )
              : "Pick a team",
            empty: !teams.length,
          })}
        />
      );
    }
    case "repository":
      return (
        <ProjectRepositoryPicker
          value={project.repository_url ?? ""}
          onChange={(repository_url) => onChange({ repository_url })}
          trigger={button({
            field,
            label: "Repository",
            icon: FolderGit2,
            value: project.repository_url
              ? shortRepoName(project.repository_url)
              : "Link repository",
            empty: !project.repository_url,
          })}
        />
      );
    case "start":
      return (
        <TaskDatePicker
          label="Start date"
          placeholder="Set start date…"
          value={project.start_on ?? ""}
          max={project.target_on}
          onChange={(start_on) => onChange({ start_on })}
          trigger={button({
            field,
            label: "Start date",
            icon: CalendarRange,
            value: project.start_on ? `Starts ${plainDay(project.start_on)}` : "Start date",
            empty: !project.start_on,
          })}
        />
      );
    case "target":
      return (
        <TaskDatePicker
          label="Target date"
          placeholder="Set target date…"
          value={project.target_on ?? ""}
          min={project.start_on}
          onChange={(target_on) => onChange({ target_on })}
          trigger={button({
            field,
            label: "Target date",
            icon: CalendarDays,
            value: project.target_on ? plainDay(project.target_on) : "Target date",
            empty: !project.target_on,
          })}
        />
      );
  }
}

function ProjectRepositoryPicker({
  value,
  onChange,
  trigger,
}: {
  value: string;
  onChange(url: string): void;
  trigger: ReactElement;
}) {
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState(value);
  const [error, setError] = useState("");

  const handleOpenChange = (next: boolean) => {
    setOpen(next);
    if (next) {
      setTyped(value);
      setError("");
    }
  };

  const apply = () => {
    const trimmed = typed.trim();
    if (!trimmed) {
      onChange("");
      setOpen(false);
      return;
    }
    const kind = trimmed.includes("://") || trimmed.includes(":") ? "url" : "github";
    const parsed = typedRepository(kind, trimmed);
    if (parsed.problem) {
      setError(parsed.problem);
      return;
    }
    onChange(parsed.url);
    setOpen(false);
  };

  return (
    <Popover open={open} onOpenChange={handleOpenChange}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent size="md" align="start" aria-label="Link repository">
        <PopoverHeader title="Repository" close={false} />
        <PopoverBody>
          <div className="flex flex-col gap-2">
            <Input
              autoFocus
              value={typed}
              aria-label="Repository URL or owner/repo"
              placeholder="owner/repo or https://github.com/owner/repo.git"
              onChange={(event) => {
                setTyped(event.target.value);
                if (error) setError("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  apply();
                }
              }}
            />
            {error ? <FieldError message={error} /> : null}
          </div>
        </PopoverBody>
        <PopoverActions>
          {value ? (
            <Button
              variant="quiet"
              onClick={() => {
                onChange("");
                setOpen(false);
              }}
            >
              Unlink
            </Button>
          ) : null}
          <Button variant="primary" onClick={apply}>
            Save
          </Button>
        </PopoverActions>
      </PopoverContent>
    </Popover>
  );
}
