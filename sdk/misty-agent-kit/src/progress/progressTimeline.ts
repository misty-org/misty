import type { AiInvocationEvent, AiProgressItem } from "../runs/invocationTypes";
import {
  connectorOf,
  isEngineTool,
  loadedTools,
  pathOf,
  plainToolNames,
  shortPath,
  toolKind,
  toolParts,
  type ToolKind,
  type ToolSubject,
} from "./toolWords";

export { toolKind, toolLabel, toolParts, type ToolKind } from "./toolWords";

export type ProgressTool = Extract<AiProgressItem, { type: "tool" }>;
type ProgressGroup =
  | { type: "note"; key: string; text: string }
  | { type: "tools"; key: string; tools: ProgressTool[] };

export function withToolEvent(
  message: { content: string; progress?: AiProgressItem[] },
  event: Extract<AiInvocationEvent, { type: `tool.${string}` }>,
): { content: string; progress: AiProgressItem[] } {
  if (event.type === "tool.started" && event.parentToolCallId)
    return { content: message.content, progress: message.progress ?? [] };
  const progress = [...(message.progress ?? [])];
  const update = (patch: Partial<ProgressTool>) => ({
    content: message.content,
    progress: progress.map((item) =>
      item.type === "tool" && item.id === event.toolCallId ? { ...item, ...patch } : item,
    ),
  });
  if (event.type === "tool.detail") {
    const tool = progress.find(
      (item): item is ProgressTool => item.type === "tool" && item.id === event.toolCallId,
    );
    const input = event.activity.input;
    const args = isEmptyArgs(input) ? undefined : input;
    const path = tool?.path || (args ? pathOf(args) : undefined);
    return update({
      activity: { ...tool?.activity, ...event.activity },
      ...(args !== undefined ? { args } : {}),
      ...(path ? { path } : {}),
    });
  }
  if (event.type !== "tool.started")
    return update({
      state: event.type === "tool.failed" ? "failed" : "completed",
      durationMs: event.durationMs,
      error: event.type === "tool.failed" ? event.error : undefined,
      ...(event.args !== undefined ? { args: event.args } : {}),
      ...(event.result !== undefined ? { result: event.result } : {}),
      ...(event.path ? { path: event.path } : {}),
      ...(event.pictures?.length ? { pictures: event.pictures } : {}),
    });
  const note = message.content.trim();
  if (note) progress.push({ type: "note", text: note });
  if (!progress.some((item) => item.type === "tool" && item.id === event.toolCallId))
    progress.push({
      type: "tool",
      id: event.toolCallId,
      name: event.toolName,
      state: "running",
      startedAt: Date.now(),
      ...(event.args !== undefined ? { args: event.args } : {}),
      ...(event.path ? { path: event.path } : {}),
    });
  return { content: "", progress };
}

function isEmptyArgs(value: unknown) {
  return (
    value === undefined ||
    value === null ||
    (typeof value === "object" && !Array.isArray(value) && !Object.keys(value).length)
  );
}

export function settleProgress(progress: AiProgressItem[] | undefined) {
  return progress?.map((item) =>
    item.type === "tool" && item.state === "running" ? { ...item, state: "failed" as const } : item,
  );
}

export function groupProgress(items: AiProgressItem[]): ProgressGroup[] {
  const groups: ProgressGroup[] = [];
  items.forEach((item, index) => {
    const last = groups[groups.length - 1];
    if (item.type === "note") {
      const text = item.text.trim();
      if (text) groups.push({ type: "note", key: `note:${index}`, text });
    } else if (last?.type === "tools") last.tools.push(item);
    else groups.push({ type: "tools", key: `tools:${item.id || index}`, tools: [item] });
  });
  return groups;
}

export interface ProgressStep extends ProgressTool {
  attempts: number;
}

export function stepsOf(tools: ProgressTool[]): ProgressStep[] {
  const steps: ProgressStep[] = [];
  for (const tool of tools) {
    const last = steps[steps.length - 1];
    if (
      last?.state === "failed" &&
      !last.stopped &&
      last.name === tool.name &&
      (last.activity?.detail ?? "") === (tool.activity?.detail ?? "")
    ) {
      steps[steps.length - 1] = {
        ...tool,
        activity: tool.activity ?? last.activity,
        attempts: last.attempts + 1,
      };
    } else steps.push({ ...tool, attempts: 1 });
  }
  return steps;
}

function objectOf(text: string): Record<string, unknown> | null {
  const trimmed = text.trim();
  if (!trimmed.startsWith("{")) return null;
  try {
    const value: unknown = JSON.parse(trimmed);
    return value && typeof value === "object" && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

export function stepArgs(step: ProgressTool): unknown {
  if (step.args !== undefined) return step.args;
  const detail = step.activity?.detail;
  return detail ? (objectOf(detail) ?? undefined) : undefined;
}

const plainTitle = (title: string | undefined) => title?.replace(/`/g, "").trim() ?? "";

/** What a step acted on: the file, command, search or page by name whenever the engine told us. */
export function stepSubject(step: ProgressTool): ToolSubject {
  const args = stepArgs(step);
  const detail = step.activity?.detail;
  const said = detail && !objectOf(detail) ? detail : "";
  const words = toolParts(step.name, false, args);
  if (words.named) return { text: words.subject, path: words.path };
  if (step.path) return { text: step.path, path: true };
  if (said) {
    const file = ["read", "edit"].includes(toolKind(step.name, args)) && !/\s/.test(said);
    if (file) return { text: said, path: true };
    return { text: /^toolsearch$/i.test(step.name) ? loadedTools(said) : plainToolNames(said) };
  }
  const summary = detail ? objectOf(detail)?.toolSummary : undefined;
  return { text: words.subject || (typeof summary === "string" ? summary : "") };
}

/** A step in the engine's own words: what it says a command or a sub-agent is for, or its title for a call that names nothing. */
export function stepSaid(step: ProgressTool): string {
  const args = stepArgs(step);
  if (["command", "agent"].includes(toolKind(step.name, args))) {
    const description =
      args && typeof args === "object" ? (args as { description?: unknown }).description : "";
    if (typeof description === "string" && description.trim()) return description.trim();
  }
  if (step.path || step.activity?.detail || toolParts(step.name, false, args).named) return "";
  return plainTitle(step.title) || (/\s/.test(step.name) ? plainTitle(step.name) : "");
}

const countWords: Partial<Record<ToolKind, [one: string, many: (count: number) => string]>> = {
  command: ["ran a command", (count) => `ran ${count} commands`],
  read: ["read a file", (count) => `read ${count} files`],
  search: ["searched the code", (count) => `searched the code ${count} times`],
  edit: ["edited a file", (count) => `edited ${count} files`],
  browser: ["used the browser", (count) => `took ${count} steps in the browser`],
  tasks: ["updated the tasks", () => "updated the tasks"],
  agent: ["ran a sub-agent", (count) => `ran ${count} sub-agents`],
  delete: ["deleted something", (count) => `deleted ${count} things`],
  send: ["sent a message", (count) => `sent ${count} messages`],
  question: ["asked you a question", (count) => `asked you ${count} questions`],
  skill: ["used a skill", (count) => `used ${count} skills`],
  other: ["used a tool", (count) => `used ${count} tools`],
};

const webWords = (name: string): [string, string, (count: number) => string] =>
  /search/i.test(name)
    ? ["web-search", "searched the web", (count) => `searched the web ${count} times`]
    : ["web-read", "read a page", (count) => `read ${count} pages`];

/** How long a name can be and still be part of a run's one line. */
const SHORT_NAME = 36;

/** The one thing of its kind a run touched, by name: "edited cart.ts", not "edited a file". */
function namedStep(step: ProgressStep): string {
  const args = stepArgs(step);
  const { verb } = toolParts(step.name, false, args);
  const subject = stepSubject(step);
  const generic = subject.text === toolParts(step.name, false).subject;
  const name = subject.path ? shortPath(subject.text).split("/").pop()! : subject.text;
  if (!name || generic || name.length > SHORT_NAME) return "";
  return `${verb.charAt(0).toLowerCase()}${verb.slice(1)} ${name}`;
}

const namedKinds = new Set<ToolKind>(["read", "edit", "command", "delete", "skill", "other"]);

/** The most things one summary line says, so it reads whole and never cuts off what failed. */
const MOST_SAID = 4;

export function runSummary(steps: ProgressStep[]): string {
  const counts = new Map<
    string,
    { words: [string, (count: number) => string]; seen: Set<string>; first: ProgressStep }
  >();
  let failed = 0;
  let stopped = 0;
  for (const step of steps) {
    if (step.state === "failed") {
      if (step.stopped) stopped += 1;
      else failed += 1;
    }
    const args = stepArgs(step);
    const kind = toolKind(step.name, args);
    const subject = stepSubject(step);
    const file = kind === "read" || kind === "edit";
    const connector = connectorOf(step.name);
    // Reading a message or making a note is no file.
    const counted = file && !subject.path && !isEngineTool(step.name) ? "other" : kind;
    let key: string = counted;
    let words = countWords[counted];
    if (connector) {
      key = `in ${connector}`;
      words = [`used ${connector}`, (count) => `used ${connector} ${count} times`];
    } else if (kind === "web") {
      const [webKey, one, many] = webWords(step.name);
      key = webKey;
      words = [one, many];
    }
    if (!words) continue;
    const entry = counts.get(key) ?? { words, seen: new Set<string>(), first: step };
    entry.seen.add(file && subject.path ? subject.text : step.id);
    counts.set(key, entry);
  }
  const parts = [...counts.values()].map(({ words, seen, first }) =>
    seen.size > 1
      ? words[1](seen.size)
      : (namedKinds.has(toolKind(first.name, stepArgs(first))) && namedStep(first)) || words[0],
  );
  if (parts.length > MOST_SAID) {
    // A long run says what it changed and ran before what it only looked at.
    const keys = [...counts.keys()];
    const rank = (index: number) => ["edit", "command"].indexOf(keys[index]!) >>> 0;
    const kept = parts
      .map((_, index) => index)
      .sort((a, b) => rank(a) - rank(b) || a - b)
      .slice(0, MOST_SAID - 1)
      .sort((a, b) => a - b);
    parts.splice(0, parts.length, ...kept.map((index) => parts[index]!), "and more");
  }
  if (failed) parts.push(`${failed} failed`);
  if (stopped) parts.push(`${stopped} stopped`);
  const text = parts.join(", ") || (steps.length === 1 ? "1 step" : `${steps.length} steps`);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function stepMeta(step: ProgressStep): string {
  if (step.state === "running") return "";
  if (step.attempts > 1) return `Tried ${step.attempts}×`;
  if (step.activity?.result) return step.activity.result;
  return step.durationMs && step.durationMs >= 1000 ? duration(step.durationMs) : "";
}

function duration(ms: number): string {
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  return seconds % 60 ? `${minutes}m ${seconds % 60}s` : `${minutes}m`;
}
