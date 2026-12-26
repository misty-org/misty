import {
  Box,
  CalendarDays,
  CircleUserRound,
  GitPullRequest,
  House,
  Inbox,
  Layers,
  ListTodo,
  Settings2,
  Tag,
  Users,
} from "lucide-react";
import { TaskStatusMark, type MenuIcon } from "@misty/ui";
import { cycleName } from "@misty/work/tasks/cycles";
import { ProjectMark, TeamMark, ViewMark } from "./ToneIcon";
import { placeNames } from "./TasksSidebar";
import type { OwnPlace, SpacePlace } from "./task_scope";
import type { TasksPageState } from "./use_tasks_page_state";

export interface PlaceChoice {
  id: string;
  label: string;
  icon?: MenuIcon;
  keywords?: string[];
  onPick(): void;
}

const placeIcons: Record<OwnPlace | SpacePlace, MenuIcon> = {
  inbox: Inbox,
  mine: CircleUserRound,
  reviews: GitPullRequest,
  calendar: CalendarDays,
  home: House,
  projects: Box,
  views: Layers,
  all: ListTodo,
  teams: Users,
  labels: Tag,
};

export const teamPlaces = (s: TasksPageState): PlaceChoice[] =>
  s.teams.map((team) => ({
    id: `team-${team.id}`,
    label: team.name,
    icon: <TeamMark setups={s.data.setups} teamId={team.id} />,
    keywords: [team.key],
    onPick: () => s.go({ kind: "team", id: team.id }),
  }));
export const projectPlaces = (s: TasksPageState): PlaceChoice[] =>
  s.work.projects.map((project) => ({
    id: `project-${project.id}`,
    label: project.name,
    icon: <ProjectMark project={project} />,
    keywords: [project.summary],
    onPick: () => s.go({ kind: "project", id: project.id }),
  }));
export const viewPlaces = (s: TasksPageState): PlaceChoice[] =>
  s.work.views.map((view) => ({
    id: `view-${view.id}`,
    label: view.name,
    icon: <ViewMark view={view} />,
    onPick: () => s.go({ kind: "view", id: view.id }),
  }));

/** Every team's cycles, or those of the team at hand. */
export const cyclePlaces = (s: TasksPageState): PlaceChoice[] =>
  (s.team ? s.placeCycles : s.work.cycles).map((cycle) => ({
    id: `cycle-${cycle.id}`,
    label: s.team
      ? cycleName(cycle)
      : `${s.teams.find((team) => team.id === cycle.team_id)?.name ?? "A team"}: ${cycleName(cycle)}`,
    onPick: () => s.go({ kind: "cycle", id: cycle.id }),
  }));

/** Every task that is read, then the projects, the views and the teams, for the page's search. */
export const everything = (s: TasksPageState, open: (id: string) => void): PlaceChoice[] => [
  ...s.allKnown
    .filter((task) => !task.archived_at)
    .map((task) => ({
      id: task.id,
      label: `${task.key} ${task.title}`,
      icon: <TaskStatusMark status={task.status} bare />,
      onPick: () => open(task.id),
    })),
  ...projectPlaces(s),
  ...viewPlaces(s),
  ...teamPlaces(s),
];

/** Every place on the page, as a command that goes there. */
export function commandPlaces(s: TasksPageState): PlaceChoice[] {
  const { team, setup } = s;
  const plain = (Object.keys(placeNames) as (OwnPlace | SpacePlace)[]).map((kind) => ({
    id: `place-${kind}`,
    label: placeNames[kind],
    icon: placeIcons[kind],
    onPick: () => s.go({ kind }),
  }));
  const inTeam: PlaceChoice[] = team
    ? [
        ...(setup?.triage
          ? [
              {
                id: "triage",
                label: "Triage",
                icon: Inbox,
                onPick: () => s.go({ kind: "triage", id: team.id }),
              },
            ]
          : []),
        ...cyclePlaces(s),
        {
          id: "team-settings",
          label: "Team settings",
          icon: Settings2,
          onPick: () => s.go({ kind: "settings", id: team.id }),
        },
      ]
    : [];
  return [...plain, ...inTeam, ...teamPlaces(s), ...projectPlaces(s), ...viewPlaces(s)].map(
    (place) => ({ ...place, label: `Go to ${place.label}` }),
  );
}
