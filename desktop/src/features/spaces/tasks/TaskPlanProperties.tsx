import { Box, Diamond, Triangle } from "lucide-react";
import { SearchablePicker, type ButtonIcon } from "@misty-ui/desktop";
import { cycleName } from "@misty/work/tasks/cycles";
import { estimateName } from "@misty/work/tasks/estimates";
import type { SpaceProject, TeamCycle } from "@misty/work/tasks/projectTypes";
import type { SpaceTask, TaskChange, TeamSetup } from "@misty/work/tasks/taskTypes";
import { CycleIcon, ProjectMark } from "./ToneIcon";
import { cycleOptions, estimateOptions, milestoneOptions, projectOptions } from "./WorkOptions";

type Planned = Pick<SpaceTask, "team_id" | "project_id" | "milestone_id" | "cycle_id" | "estimate">;

interface PlanFact {
  field: "project" | "milestone" | "cycle" | "estimate";
  label: string;
  icon: ButtonIcon;
  empty: boolean;
  value: string;
}

/**
 * What a task is planned in: its project, that project's milestone, its cycle and its size. Each
 * is there only where the task's team has any use for it, and is drawn by `button`.
 */
export function PlanPickers({
  task,
  setup,
  projects,
  cycles,
  onChange,
  only,
  button,
}: {
  task: Planned;
  setup: TeamSetup | undefined;
  projects: readonly SpaceProject[];
  cycles: readonly TeamCycle[];
  onChange(change: TaskChange): void;
  /** Leaves the rest out. */
  only?: readonly PlanFact["field"][];
  button(fact: PlanFact): React.ReactElement;
}) {
  const project = projects.find((item) => item.id === task.project_id);
  const milestone = project?.milestones.find((item) => item.id === task.milestone_id);
  const cycle = cycles.find((item) => item.id === task.cycle_id);
  const inProjects = projectOptions(projects, task.team_id, task.project_id);
  const inCycles = cycleOptions(cycles, task.team_id, task.cycle_id);
  const scale = setup?.estimates ?? "";
  const shows = (field: PlanFact["field"]) => only?.includes(field) ?? true;
  return (
    <>
      {shows("project") && inProjects.length > 1 ? (
        <SearchablePicker
          label="Project"
          value={task.project_id ?? ""}
          options={inProjects}
          searchLabel="Add to project…"
          emptyLabel="No projects match"
          onPick={(project_id) => onChange({ project_id })}
          trigger={button({
            field: "project",
            label: "Project",
            icon: project ? <ProjectMark project={project} /> : Box,
            empty: !project,
            value: project?.name ?? "Add to project",
          })}
        />
      ) : null}
      {shows("milestone") && project?.milestones.length ? (
        <SearchablePicker
          label="Milestone"
          value={task.milestone_id ?? ""}
          options={milestoneOptions(project)}
          searchLabel="Set milestone…"
          emptyLabel="No milestones match"
          onPick={(milestone_id) => onChange({ milestone_id })}
          trigger={button({
            field: "milestone",
            label: "Milestone",
            icon: Diamond,
            empty: !milestone,
            value: milestone?.name ?? "Set milestone",
          })}
        />
      ) : null}
      {shows("cycle") && inCycles.length > 1 ? (
        <SearchablePicker
          label="Cycle"
          value={task.cycle_id ?? ""}
          options={inCycles}
          searchLabel="Add to cycle…"
          emptyLabel="No cycles match"
          onPick={(cycle_id) => onChange({ cycle_id })}
          trigger={button({
            field: "cycle",
            label: "Cycle",
            icon: CycleIcon,
            empty: !cycle,
            value: cycle ? cycleName(cycle) : "Add to cycle",
          })}
        />
      ) : null}
      {shows("estimate") && scale ? (
        <SearchablePicker
          label="Estimate"
          value={task.estimate ? String(task.estimate) : ""}
          options={estimateOptions(scale)}
          searchLabel="Set estimate…"
          emptyLabel="No estimates match"
          onPick={(value) => onChange({ estimate: value ? Number(value) : null })}
          trigger={button({
            field: "estimate",
            label: "Estimate",
            icon: Triangle,
            empty: !task.estimate,
            value: task.estimate ? estimateName(task.estimate, scale) : "Set estimate",
          })}
        />
      ) : null}
    </>
  );
}
