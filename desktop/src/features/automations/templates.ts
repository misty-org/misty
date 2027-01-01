import { startedChat, type StartedWorkflow } from "@misty/agent-kit/build/triggers";
import { newWorkflow } from "./workflowActions";
import { newId } from "./workflowGraph";

const at = (cron: string) => ({
  type: "schedule" as const,
  name: "Schedule",
  values: {
    schedule: {
      cron,
      timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
    },
  },
});

/** Workflows that are ready but for an account and a folder. Each one opens in the editor before it does anything. */
export const templates: readonly (StartedWorkflow & { description: string })[] = [
  {
    name: "Morning summary",
    description: "Every weekday at 8, sum up what changed in a project since the last working day.",
    start: at("0 8 * * 1-5"),
    chat: {
      prompt:
        "Sum up what changed in this repository since the last working day: the commits on every branch, and what is still unfinished. Write for someone who starts their day with it. Begin with what needs a decision. Don't change anything.",
    },
  },
  {
    name: "Fix failed checks",
    description: "When a check fails on a pull request, find out why and fix it.",
    start: { type: "github_trigger", name: "GitHub", values: { event: "check_failed" } },
    chat: {
      base: "<github.branch>",
      prompt:
        "These checks failed on pull request <github.number> of <github.repository>, <github.title>: <github.checkNames>.\n\nTheir pages: <github.checks>\n\nFind out why, fix it here and run the same checks. Commit the fix but don't push it. Say what was wrong and what you changed.",
    },
  },
  {
    name: "Update dependencies",
    description:
      "Every Monday at 9, update what a project depends on and check that it still works.",
    start: at("0 9 * * 1"),
    chat: {
      prompt:
        "Update the dependencies of this project to their newest compatible versions. Read the release notes of the larger ones, fix what the updates break, and run the project's own checks. Commit it but don't push it. List what you updated, and what you left alone and why.",
    },
  },
  {
    name: "Sort errors",
    description: "When Sentry sees a new error, find its cause and say how urgent it is.",
    start: { type: "sentry_trigger", name: "Sentry", values: { event: "new" } },
    chat: {
      prompt:
        "Sentry saw a new error in <sentry.project>: <sentry.title>, in <sentry.culprit>. It happened <sentry.count> times to <sentry.users> people. Its page: <sentry.url>\n\nFind the cause in this code. Say how urgent it is, who it hits and how you would fix it. Don't change anything yet.",
    },
  },
  {
    name: "Keep docs current",
    description: "When a pull request is merged, update the docs it made out of date.",
    start: { type: "github_trigger", name: "GitHub", values: { event: "merged" } },
    chat: {
      base: "<github.base>",
      prompt:
        "Pull request <github.number> of <github.repository> was merged: <github.title>.\n\n<github.body>\n\nLook at what it changed and update the docs in this repository that are wrong now. Keep their style. Commit it but don't push it. If nothing is out of date, say so and change nothing.",
    },
  },
  {
    name: "Work from Slack",
    description:
      "When you mention your Slack app, an agent does the work and answers in the thread.",
    start: { type: "slack_trigger", name: "Slack", values: { event: "mention" } },
    chat: { prompt: "<slack.author> asked this in <slack.channelName> on Slack:\n\n<slack.text>" },
  },
  {
    name: "Work on Linear issues",
    description: "When an issue is assigned to you, an agent works on it and answers in the issue.",
    start: { type: "linear_trigger", name: "Linear", values: { event: "assigned" } },
    chat: {
      prompt:
        "Work on this Linear issue: <linear.identifier> <linear.title>.\n\n<linear.text>\n\nCommit your work but don't push it. Say what you did.",
    },
  },
];

export const startFromTemplate = (template: StartedWorkflow): Promise<string | undefined> =>
  newWorkflow({
    name: template.name,
    description: template.description,
    ...startedChat(template, newId),
  });
