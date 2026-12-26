import type { ReactElement } from "react";
import { CalendarDays, CalendarRange, Users } from "lucide-react";
import {
  PriorityMark,
  SearchablePicker,
  TaskStatusMark,
  taskPriorityName,
  type ButtonIcon,
} from "@misty/ui";
import type { ProjectChange, ProjectStatus, SpaceProject } from "@misty/work/tasks/project_types";
import { projectStatusMarks, projectStatusNames } from "@misty/work/tasks/project_words";
import { plainDay } from "@misty/work/tasks/task_dates";
import type { SpaceTeam, TaskPriority, TeamSetup } from "@misty/work/tasks/task_types";
import { ManyPicker } from "@/features/spaces/tasks/ManyPicker";
import { TaskPersonFace, type TaskPeople } from "@/features/spaces/tasks/TaskFace";
import { TaskDatePicker } from "@/features/spaces/tasks/TaskPickers";
import { TeamMark } from "@/features/spaces/tasks/ToneIcon";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { projectSubjectOptions } from "@/features/spaces/tasks/WorkOptions";

export type ProjectField =
  "status" | "priority" | "lead" | "members" | "teams" | "start" | "target";

/** The facts of a project, saved already or still being made. */
export type ProjectFactsOf = Pick<
  SpaceProject,
  "status" | "priority" | "lead_user_id" | "member_ids" | "team_ids" | "start_on" | "target_on"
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
