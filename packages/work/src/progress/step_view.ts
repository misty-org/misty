import type { AiProgressItem } from "../runs/invocation_types";
import { countEditLines, type EditLineStat } from "./edit_line_stats";
import {
  groupProgress,
  settleProgress,
  stepArgs,
  stepMeta,
  stepSaid,
  stepsOf,
  stepTarget,
  toolKind,
  toolParts,
  type ProgressStep,
} from "./progress_timeline";
import { usageLimitNotice } from "./usage_limits";

export type StepEntry = { type: "step"; key: string; step: ProgressStep };
export type NoteEntry = { type: "note"; key: string; text: string };
export type RunItem = StepEntry | { type: "explore"; key: string; steps: ProgressStep[] };

/** What the agent said and the runs of steps between, in order. A step still running is left to the status line. */
export function progressParts(
  items: AiProgressItem[],
  live: boolean,
): (NoteEntry | [StepEntry, ...StepEntry[]])[] {
  const steps = live ? items : (settleProgress(items) ?? items);
  const parts: (NoteEntry | [StepEntry, ...StepEntry[]])[] = [];
  for (const group of groupProgress(steps)) {
    if (group.type === "note") {
      parts.push({ type: "note", key: group.key, text: group.text });
      continue;
    }
    stepsOf(group.tools).forEach((step, index) => {
      if (live && step.state === "running") return;
      const entry: StepEntry = { type: "step", key: step.id || `${group.key}:${index}`, step };
      const last = parts[parts.length - 1];
      if (Array.isArray(last)) last.push(entry);
      else parts.push([entry]);
    });
  }
  return parts;
}

/** Whether a step only looked at something. Several in a row are shown as one. */
export const exploring = (step: ProgressStep) => {
  const kind = toolKind(step.name);
  return (kind === "read" || kind === "search") && step.state !== "failed";
};

export function exploreGroups(steps: readonly StepEntry[]): RunItem[] {
  const items: RunItem[] = [];
  let group: StepEntry[] = [];
  const flush = () => {
    if (group.length > 1)
      items.push({ type: "explore", key: group[0]!.key, steps: group.map((entry) => entry.step) });
    else items.push(...group);
    group = [];
  };
  for (const entry of steps) {
    if (exploring(entry.step)) group.push(entry);
    else {
      flush();
      items.push(entry);
    }
  }
  flush();
  return items;
}

export function exploreSummary(steps: readonly ProgressStep[]) {
  const reads = steps.filter((step) => toolKind(step.name) === "read").length;
  const searches = steps.length - reads;
  return [
    reads ? (reads === 1 ? "1 file" : `${reads} files`) : "",
    searches ? (searches === 1 ? "1 search" : `${searches} searches`) : "",
  ]
    .filter(Boolean)
    .join(", ");
}

export const stepNotFinished = "This step didn't finish.";

/** Why a step failed, in one line. */
export function failureLine(step: ProgressStep): string {
  const notice = usageLimitNotice(step.error);
  if (notice) return notice;
  const lines = (step.error || step.activity?.output || "")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  return lines[lines.length - 1] ?? stepNotFinished;
}

export interface StepView {
  /** What it did, such as "Edited". */
  verb: string;
  /** What the agent said the step is for. */
  said: string;
  target: string;
  lines: EditLineStat | null;
  /** How it ended, such as "Failed" or how long it took. */
  end: string;
  failed: boolean;
  running: boolean;
}

/** One step's row, in the words every app uses. */
export function stepView(step: ProgressStep): StepView {
  const running = step.state === "running";
  const failed = step.state === "failed";
  return {
    verb: toolParts(step.name, running, stepArgs(step)).verb,
    said: stepSaid(step),
    target: stepTarget(step),
    lines: step.args === undefined ? null : countEditLines(step.args),
    end: failed ? (step.attempts > 1 ? `Failed ${step.attempts}×` : "Failed") : stepMeta(step),
    failed,
    running,
  };
}

/** Text without its Markdown signs, for one quiet line. */
export const plainLine = (text: string) =>
  text
    .replace(/[`*_#>]+/g, "")
    .replace(/\s+/g, " ")
    .trim();

/** The step going on right now, whose output can be looked at. */
export function runningStep(items: readonly AiProgressItem[] | undefined): ProgressStep | null {
  const running = [...(items ?? [])]
    .reverse()
    .find((item) => item.type === "tool" && item.state === "running");
  return running?.type === "tool" ? { ...running, attempts: 1 } : null;
}

export function tookText(ms: number): string {
  const seconds = Math.max(1, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return seconds % 60 ? `${minutes}m ${seconds % 60}s` : `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  return minutes % 60 ? `${hours}h ${minutes % 60}m` : `${hours}h`;
}
