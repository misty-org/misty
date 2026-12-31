import { dayString } from "@misty-ui/shared/tasks";
import type { TeamCycle } from "./projectTypes";
import { plainDay } from "./taskDates";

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

/** How many of a team's last finished cycles say what it gets done in one. */
const pastCounted = 3;

/** How many tasks a team usually finishes in a cycle, once it has finished one. */
export function cycleCapacity(cycles: readonly TeamCycle[], teamId: string, today?: string) {
  const past = cyclesInOrder(cycles, teamId, today).past.slice(0, pastCounted);
  if (!past.length) return undefined;
  return Math.round(past.reduce((sum, cycle) => sum + cycle.done_count, 0) / past.length);
}

/** How many days a cycle has in all. */
export const cycleLength = (cycle: Pick<TeamCycle, "starts_on" | "ends_on">) =>
  Math.round((Date.parse(cycle.ends_on) - Date.parse(cycle.starts_on)) / 86_400_000) + 1;

export const shareOf = (part: number, whole: number) =>
  whole ? Math.round((part / whole) * 100) : 0;
