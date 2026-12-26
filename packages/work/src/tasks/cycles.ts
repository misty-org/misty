import { dayString } from "@misty/ui/tasks";
import type { TeamCycle } from "./project_types";
import { plainDay } from "./task_dates";

export const cycleName = (cycle: Pick<TeamCycle, "name" | "number">) =>
  cycle.name || `Cycle ${cycle.number}`;

export const cycleDays = (cycle: Pick<TeamCycle, "starts_on" | "ends_on">) =>
  `${plainDay(cycle.starts_on)} – ${plainDay(cycle.ends_on)}`;

export type CycleTime = "past" | "current" | "upcoming";

export function cycleTime(
  cycle: Pick<TeamCycle, "starts_on" | "ends_on" | "completed_at">,
  today = dayString(new Date()),
): CycleTime {
  if (cycle.completed_at || cycle.ends_on < today) return "past";
  return cycle.starts_on > today ? "upcoming" : "current";
}

export const currentCycle = (cycles: readonly TeamCycle[], teamId: string, today?: string) =>
  cycles.find((cycle) => cycle.team_id === teamId && cycleTime(cycle, today) === "current");

/** A team's cycles as they come: the current one, the next ones, then the past from the latest. */
export function cyclesInOrder(cycles: readonly TeamCycle[], teamId: string, today?: string) {
  const own = cycles.filter((cycle) => cycle.team_id === teamId);
  const at = (time: CycleTime) => own.filter((cycle) => cycleTime(cycle, today) === time);
  return {
    current: at("current")[0],
    upcoming: at("upcoming").sort((a, b) => a.number - b.number),
    past: at("past").sort((a, b) => b.number - a.number),
  };
}

export const shareOf = (part: number, whole: number) =>
  whole ? Math.round((part / whole) * 100) : 0;
