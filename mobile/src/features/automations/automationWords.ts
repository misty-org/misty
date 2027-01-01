import { askBuild } from "@misty/agent-kit/build/buildRequests";
import { triggerEvents, type MissedKey, type MissedStart, type TriggerKind } from "@misty/agent-kit/build/triggers";
import { FolderGit2, MessagesSquare, Clock, type LucideIcon } from "lucide-react-native";
import { clock, isSameDay } from "@/features/spaces/chats/time";

export type StartKind = TriggerKind | "schedule";

/** A workflow of a computer, as its list says it. `live` is nothing for one that is only a draft. */
export type ListedWorkflow = {
  id: string;
  name: string;
  description: string;
  live: number | null;
  paused: boolean;
  nextRunAt: number | null;
  listens: TriggerKind[];
  trouble: string | null;
};
export type WorkflowRun = {
  id: string;
  status: string;
  error: string | null;
  startedAt: number;
  chats: string[];
  /** What started it, such as an issue's title. */
  event: string | null;
};

/** Every workflow, also the ones that run at set times or are paused, which the list of triggers leaves out. */
export const listWorkflows = async (host: string) => (await askBuild<{ workflows: ListedWorkflow[] }>("triggers", { ask: "workflows" }, host)).workflows;
export const workflowRuns = (workflow: string, host: string) => askBuild<WorkflowRun[]>("triggers", { ask: "runs", workflow, limit: 8 }, host);

export const kindNames: Record<StartKind, string> = {
  schedule: "Set times",
  github_trigger: "GitHub",
  linear_trigger: "Linear",
  slack_trigger: "Slack",
  sentry_trigger: "Sentry",
  chat_trigger: "Finished chat",
};
export const kindIcons: Partial<Record<StartKind, LucideIcon>> = { schedule: Clock, github_trigger: FolderGit2, chat_trigger: MessagesSquare };

type EventOf<Kind extends TriggerKind> = (typeof triggerEvents)[Kind][number];
export const eventNames: { [Kind in TriggerKind]: Record<EventOf<Kind>, string> } = {
  github_trigger: {
    opened: "A pull request is opened",
    updated: "A pull request gets new commits",
    merged: "A pull request is merged",
    review: "A review is submitted",
    check_failed: "A check fails",
  },
  linear_trigger: { created: "An issue is created", changed: "An issue changes", labelled: "An issue gets a label", assigned: "An issue is assigned" },
  slack_trigger: { mention: "Someone mentions it", message: "Someone writes a message", reaction: "Someone reacts to a message" },
  sentry_trigger: { new: "An error is new", returning: "A fixed error comes back" },
  chat_trigger: { any: "A chat finishes, well or not", done: "A chat finishes well", failed: "A chat fails" },
};
export const eventName = (kind: TriggerKind, event: string | null) => (eventNames[kind] as Record<string, string>)[event ?? ""] ?? kindNames[kind];

export const atText = (at: number) => (isSameDay(at, Date.now()) ? clock(at) : new Date(at).toLocaleString(undefined, { weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }));

export const missedKey = ({ workflowId, block, key }: MissedStart): MissedKey => ({ workflowId, block, key });

export function missedText({ kind, title, times, at, until }: MissedStart) {
  if (kind === "schedule") return times && times > 1 ? `${times} set times, the last one ${atText(at)}` : `Its set time, ${atText(at)}`;
  return until ? `Anything in Slack from ${atText(at)} to ${atText(until)}` : `${title}, ${atText(at)}`;
}

/** How a workflow stands, in a few words. */
export function workflowLine({ live, paused, listens, nextRunAt, trouble }: ListedWorkflow) {
  if (live === null) return "Off";
  if (paused) return "Paused";
  if (trouble) return trouble;
  if (nextRunAt) return `Next ${atText(nextRunAt)}`;
  return listens.length ? `Listens to ${[...new Set(listens)].map((kind) => kindNames[kind]).join(", ")}` : "On";
}
