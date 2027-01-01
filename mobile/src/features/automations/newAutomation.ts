import type { StartedWorkflow, TriggerKind } from "@misty/agent-kit/build/triggers";
import { cronFromFriendly, validateCron, type FriendlySchedule } from "@misty/agent-kit/bots/scheduleTimes";
import type { StartKind } from "./automationWords";

/** What is typed for each service, one line for each field of its block. */
export type StartField = { id: string; label: string; hint?: string; placeholder?: string; many?: boolean; needed?: boolean; only?: string };

const people = (hint: string): StartField => ({ id: "people", label: "Who else can start it", many: true, hint: `${hint} Leave it empty and only what you do yourself starts it.` });

export const startFields: Record<TriggerKind, StartField[]> = {
  github_trigger: [
    { id: "repository", label: "Repositories", placeholder: "owner/name", hint: "One on each line, ten at most.", many: true, needed: true },
    { id: "base", label: "Base branch", placeholder: "Any branch" },
    { id: "label", label: "Label", placeholder: "Any label" },
    people("GitHub names, one on each line."),
  ],
  linear_trigger: [
    { id: "team", label: "Team", placeholder: "Any team, or a key like ENG" },
    { id: "project", label: "Project", placeholder: "Any project" },
    { id: "label", label: "Label", placeholder: "Any label" },
    { id: "assignee", label: "Assigned to", placeholder: "You", hint: "An email address. Empty means the user the key belongs to.", only: "assigned" },
    people("Email addresses, one on each line."),
  ],
  slack_trigger: [
    { id: "channel", label: "Channels", placeholder: "Any channel it is in", hint: "One on each line, such as #dev.", many: true },
    { id: "reaction", label: "Reaction", placeholder: "Any reaction, or a name like eyes", only: "reaction" },
    people("Email addresses or member IDs, one on each line. With a bot’s token, list yourself too."),
  ],
  sentry_trigger: [
    { id: "organization", label: "Organization", hint: "Its short name in Sentry’s addresses.", needed: true },
    { id: "project", label: "Project", hint: "Its short name in Sentry’s addresses.", needed: true },
  ],
  chat_trigger: [],
};

/** The first block's name. What it answers is written with it, in small letters. */
const blockNames: Record<StartKind, string> = { schedule: "Schedule", github_trigger: "GitHub", linear_trigger: "Linear", slack_trigger: "Slack", sentry_trigger: "Sentry", chat_trigger: "Chat" };

/** What happened, told to the agent under what the person asks. The computer fills it in and treats it as others' words. */
function happened(kind: StartKind, event: string) {
  switch (kind) {
    case "github_trigger": {
      const pull = "Pull request <github.number> of <github.repository>: <github.title>\n<github.url>";
      if (event === "check_failed") return `${pull}\nThese checks failed: <github.checkNames>\n<github.checks>`;
      return `${pull}\n\n${event === "review" ? "The review: <github.review>" : "<github.body>"}`;
    }
    case "linear_trigger":
      return "Linear issue <linear.identifier>: <linear.title>\n<linear.url>\n\n<linear.text>";
    case "slack_trigger":
      return "<slack.author> wrote in <slack.channelName> on Slack:\n\n<slack.text>";
    case "sentry_trigger":
      return "Error in <sentry.project>: <sentry.title>, in <sentry.culprit>. It happened <sentry.count> times to <sentry.users> people.\n<sentry.url>";
    case "chat_trigger":
      return "A chat in <chat.folder> ended as <chat.state>. The last thing its agent said:\n\n<chat.answer>";
    default:
      return "";
  }
}

export type AutomationForm = {
  name: string;
  kind: StartKind;
  event: string;
  account?: string;
  values: Record<string, string>;
  schedule: FriendlySchedule;
  timezone: string;
  prompt: string;
  /** Without one Misty asks each time. */
  folder?: string;
};

/** Why it can't be made yet, in words for the person. */
export function missingIn({ name, kind, event, account, values, schedule, prompt }: AutomationForm): string | undefined {
  if (!prompt.trim()) return "Say what the agent should do.";
  if (!name.trim()) return "Give it a name.";
  if (kind === "schedule") {
    if (schedule.kind === "weekdays" && !schedule.days.length) return "Pick at least one day.";
    const checked = validateCron(cronFromFriendly(schedule));
    return checked.valid ? undefined : checked.error;
  }
  if (kind !== "chat_trigger" && !account) return "Pick an account.";
  const empty = startFields[kind].find((field) => field.needed && (!field.only || field.only === event) && !values[field.id]?.trim());
  if (empty) return `Fill in ${empty.label.toLowerCase()}.`;
  if (kind !== "github_trigger") return;
  const repositories = (values.repository ?? "").split("\n").map((line) => line.trim()).filter(Boolean);
  if (repositories.length > 10) return "Ten repositories at most.";
  const wrong = repositories.find((line) => !/^[\w.-]+\/[\w.-]+$/.test(line));
  return wrong && `${wrong} isn’t a repository. Write it as owner/name.`;
}

export function automationOf({ name, kind, event, account, values, schedule, timezone, prompt, folder }: AutomationForm): StartedWorkflow {
  const about = happened(kind, event);
  const filled = kind === "schedule" ? [] : startFields[kind].filter((field) => !field.only || field.only === event).flatMap(({ id }) => (values[id]?.trim() ? [[id, values[id].trim()] as const] : []));
  return {
    name: name.trim(),
    start: {
      type: kind,
      name: blockNames[kind],
      values: kind === "schedule" ? { schedule: { cron: cronFromFriendly(schedule), timezone } } : { event, ...(account ? { account } : {}), ...Object.fromEntries(filled) },
    },
    chat: {
      prompt: [prompt.trim(), about].filter(Boolean).join("\n\n"),
      ...(folder ? { folders: [{ folder, when: "any" as const }] } : {}),
      ...(kind === "github_trigger" ? (event === "check_failed" ? { base: "<github.branch>" } : event === "merged" ? { base: "<github.base>" } : {}) : {}),
    },
  };
}
