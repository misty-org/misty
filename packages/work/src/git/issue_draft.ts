import type { ForgeIssue } from "./repository_types";

/** What a repository offers to start an issue from. */
export interface IssueTemplate {
  key: string;
  name: string;
  about: string;
  title: string;
  body: string;
  labels: string[];
  assignees: string[];
}

export interface IssueTemplates {
  viewer: string;
  revision: string;
  blankIssuesEnabled: boolean;
  templates: IssueTemplate[];
}

/** An issue while it is written. Names are typed with commas between them. */
export interface IssueDraft {
  title: string;
  body: string;
  labelText: string;
  /** Labels with a comma of their own, which can't be typed. */
  literal: string[];
  assigneeText: string;
}

export const labelsTyped = (labels: string[]) => ({
  labelText: labels.filter((label) => !label.includes(",")).join(", "),
  literal: labels.filter((label) => label.includes(",")),
});

export const startedIssue = (template?: IssueTemplate): IssueDraft => ({
  title: template?.title ?? "",
  body: template?.body ?? "",
  ...labelsTyped(template?.labels ?? []),
  assigneeText: template?.assignees.join(", ") ?? "",
});

/** The names someone typed, each once. */
export function namesTyped(value: string, literal: string[] = []) {
  const names = new Map<string, string>();
  for (const raw of [...value.split(","), ...literal]) {
    const name = raw.trim();
    if (name && !names.has(name.toLowerCase())) names.set(name.toLowerCase(), name);
  }
  return [...names.values()];
}

export const issueMade = (metadataApplied: boolean) =>
  metadataApplied
    ? "Issue created."
    : "Issue created. GitHub didn’t apply all labels or assignees.";

/** The task that stands for an issue. */
export const issueTask = ({ number, title, url }: ForgeIssue) => ({
  title: `#${number} ${title}`,
  description: url ? `Linked issue: ${url}` : "",
});

/** What an agent is told when it starts on an issue. */
export const issuePrompt = ({ number, title, url, body }: ForgeIssue) =>
  `Work on issue #${number}: ${title}${url ? `\n${url}` : ""}${body?.trim() ? `\n\n${body.trim()}` : ""}`;
