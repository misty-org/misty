import { Activity, Box } from "lucide-react";
import {
  PriorityMark,
  TaskStatusMark,
  Text,
  type MenuIcon,
  type SearchablePickerOption,
} from "@misty-ui/desktop";
import { cycleDays, cycleName, cyclesInOrder } from "@misty/core/tasks/cycles";
import { estimateChoices } from "@misty/core/tasks/estimates";
import { projectChoices, type ProjectSubject } from "@misty/core/tasks/projectLists";
import {
  projectIsOpen,
  type ProjectHealth,
  type SpaceProject,
  type TeamCycle,
} from "@misty/core/tasks/projectTypes";
import { projectStatusMarks } from "@misty/core/tasks/projectWords";
import type { ProjectStatus } from "@misty/core/tasks/projectTypes";
import type {
  EstimateScale,
  SpaceTeam,
  TaskPriority,
  TeamSetup,
} from "@misty/core/tasks/taskTypes";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { ProjectMark, TeamMark } from "./ToneIcon";

const none = (label: string, icon?: MenuIcon): SearchablePickerOption => ({
  value: "",
  id: "none",
  label,
  icon,
});

/** The projects of a team that a task can be put in, with the one it is in already. */
export const projectOptions = (
  projects: readonly SpaceProject[],
  teamId?: string,
  current?: string,
): SearchablePickerOption[] => [
  none("No project", Box),
  ...projects
    .filter(
      (project) =>
        project.id === current ||
        (projectIsOpen(project) && (!teamId || project.team_ids.includes(teamId))),
    )
    .map((project) => ({
      value: project.id,
      label: project.name,
      icon: <ProjectMark project={project} />,
    })),
];

export const milestoneOptions = (project: SpaceProject | undefined): SearchablePickerOption[] => [
  none("No milestone"),
  ...(project?.milestones ?? []).map(({ id, name }) => ({ value: id, label: name })),
];

export function cycleOptions(
  cycles: readonly TeamCycle[],
  teamId: string,
  current?: string,
): SearchablePickerOption[] {
  const { current: now, upcoming, past } = cyclesInOrder(cycles, teamId);
  return [
    none("No cycle"),
    ...[...(now ? [now] : []), ...upcoming, ...past.filter(({ id }) => id === current)].map(
      (cycle) => ({
        value: cycle.id,
        label: cycleName(cycle),
        detail: cycle === now ? "Current" : cycleDays(cycle),
      }),
    ),
  ];
}

export const estimateOptions = (scale: EstimateScale): SearchablePickerOption[] => [
  none("No estimate"),
  ...estimateChoices(scale).map(({ value, label }) => ({
    value: String(value),
    label,
  })),
];

const healthTones = { on_track: "done", at_risk: "waiting", off_track: "failed" } as const;

/** How a project is going, as the pulse in its color. */
export const HealthMark = ({ health }: { health?: ProjectHealth }) => (
  <Text bare tone={health ? healthTones[health] : "muted"} className="flex shrink-0">
    <Activity aria-hidden="true" />
  </Text>
);

/** What a choice about a project is drawn as. */
export function projectChoiceIcon(
  subject: ProjectSubject,
  value: string,
  { people, setups }: { people: TaskPeople; setups: readonly TeamSetup[] },
): React.ReactElement {
  switch (subject) {
    case "status":
      return <TaskStatusMark status={projectStatusMarks[value as ProjectStatus]} bare />;
    case "priority":
      return <PriorityMark priority={value as TaskPriority} bare />;
    case "health":
      return <HealthMark health={value === "none" ? undefined : (value as ProjectHealth)} />;
    case "lead":
      return (
        <TaskPersonFace
          userId={value === "none" ? undefined : value}
          people={people}
          size="glyph"
        />
      );
    case "member":
      return <TaskPersonFace userId={value} people={people} size="glyph" />;
    case "team":
      return <TeamMark setups={setups} teamId={value} />;
  }
}

export const projectSubjectOptions = (
  subject: ProjectSubject,
  from: { teams: readonly SpaceTeam[]; people: TaskPeople; setups: readonly TeamSetup[] },
): SearchablePickerOption[] =>
  projectChoices(subject, { teams: from.teams, members: from.people.members }).map((choice) => ({
    ...choice,
    icon: projectChoiceIcon(subject, choice.value, from),
  }));
