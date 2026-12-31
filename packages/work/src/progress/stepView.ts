import type { AiProgressItem } from "../runs/invocationTypes";
import { countEditLines, type EditLineStat } from "./editLineStats";
import {
  groupProgress,
  settleProgress,
  stepArgs,
  stepMeta,
  stepSaid,
  stepsOf,
  stepSubject,
  toolKind,
  toolParts,
  type ProgressStep,
  type ToolKind,
} from "./progressTimeline";
import { shortPath } from "./toolWords";
import { usageLimitNotice } from "./usageLimits";

export type StepEntry = { type: "step"; key: string; step: ProgressStep };
export type NoteEntry = { type: "note"; key: string; text: string };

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

/** How many of its latest steps a run shows while the agent works through it. */
export const LATEST_STEPS = 5;

export const stepNotFinished = "This step didn't finish.";

const stoppedLines = { stopped: "This step was stopped.", skipped: "This step didn't run." };

/** Why a step failed, in one line. */
export function failureLine(step: ProgressStep): string {
  const notice = usageLimitNotice(step.error);
  if (notice) return notice;
  const lines = (step.error || step.activity?.output || "")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  return lines[lines.length - 1] ?? (step.stopped ? stoppedLines[step.stopped] : stepNotFinished);
}

export interface StepView {
  kind: ToolKind;
  /** What it did, such as "Edited", or didn't: "Failed editing". */
  verb: string;
  /** What the agent said the step is for. */
  said: string;
  target: string;
  /** The target's whole path, when it is a file. */
  path?: string;
  lines: EditLineStat | null;
  /** How it ended, such as how long it took or how often it was tried. */
  end: string;
  failed: boolean;
  /** It was stopped or never ran, which is no failure. */
  stopped: boolean;
  running: boolean;
}

/** One step's row, in the words every app uses. `folder` is the project's, which its files are named from. */
export function stepView(step: ProgressStep, folder?: string): StepView {
  const running = step.state === "running";
  const stopped = step.state === "failed" && Boolean(step.stopped);
  const failed = step.state === "failed" && !stopped;
  const args = stepArgs(step);
  const subject = stepSubject(step);
  const said = stepSaid(step);
  const { verb } = toolParts(step.name, running || failed || stopped, args);
  const ending = failed
    ? "Failed"
    : stopped
      ? step.stopped === "skipped"
        ? "Skipped"
        : "Stopped"
      : "";
  const tried = step.attempts > 1 ? ` ${step.attempts}×` : "";
  return {
    kind: toolKind(step.name, args),
    verb: ending ? `${ending} ${verb.charAt(0).toLowerCase()}${verb.slice(1)}` : verb,
    said,
    target: subject.path ? shortPath(subject.text, folder) : subject.text,
    path: subject.path ? subject.text : undefined,
    lines: step.args === undefined ? null : countEditLines(step.args),
    // The verb already says it failed, except where the agent's own words stand in its place.
    end: !ending ? stepMeta(step) : said ? `${ending}${tried}` : tried && `Tried${tried}`,
    failed,
    stopped,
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
