import type { ExternalIssueTarget, ExternalTrackerProvider } from "@misty-ui/shared/review";
import { trackerLookup } from "@misty/core/git/trackerReferences";
import { agentAccountId } from "@features/agents";
import {
  findTrackerIssues,
  isConnected,
  prepareTrackerIssue,
  readTracker,
  saveTrackerIssue,
} from "@features/build/workspaces/trackerConnection";
import { has, needAgreement, text, type Input } from "@app/desktop-shell/window-tools/hub/shared";
import type { Here } from "@app/desktop-shell/window-tools/windowTools";

const NAMES: Record<ExternalTrackerProvider, string> = { linear: "Linear", jira: "Jira" };
const scopeOf = ({ buildScope }: Here) => buildScope || agentAccountId() || "local";

async function connectionOf(input: Input, here: Here) {
  const tracker = text(input.tracker) as ExternalTrackerProvider;
  const connection = await readTracker(scopeOf(here), tracker).catch(() => undefined);
  if (!connection || !isConnected(connection))
    throw new Error(
      `${NAMES[tracker]} isn't connected. The owner connects it in Build, where a thread starts from an issue.`,
    );
  return connection;
}

async function issueOf(input: Input, here: Here) {
  const connection = await connectionOf(input, here);
  const lookup = trackerLookup(text(input.key), connection);
  if (!lookup?.match) throw new Error("Give the issue's key, such as ENG-123, or its address.");
  const [issue] = await findTrackerIssues(scopeOf(here), connection, lookup);
  if (!issue?.id) throw new Error(`${NAMES[connection.provider]} has no issue ${text(input.key)}.`);
  const target: ExternalIssueTarget = { kind: "edit", key: issue.key, id: issue.id };
  return { connection, issue, target };
}

const named = <T extends { name: string }>(list: readonly T[], name: string, what: string): T => {
  const found = list.find((each) => each.name.toLowerCase() === name.toLowerCase());
  if (!found)
    throw new Error(
      `There is no ${what} “${name}”. It can be ${list.map((each) => each.name).join(", ")}.`,
    );
  return found;
};

export const issueTools = {
  "issues.trackers": async (_input: Input, here: Here) => ({
    trackers: await Promise.all(
      (["linear", "jira"] as const).map(async (tracker) => {
        const status = await readTracker(scopeOf(here), tracker).catch(() => undefined);
        return {
          tracker,
          connected: Boolean(status?.connected),
          ...(status?.siteUrl ? { site: status.siteUrl } : {}),
        };
      }),
    ),
  }),

  "issues.search": async (input: Input, here: Here) => {
    const connection = await connectionOf(input, here);
    const lookup = trackerLookup(text(input.query), connection);
    if (!lookup)
      throw new Error("Use an issue key, words of its title or an address of this tracker.");
    const issues = await findTrackerIssues(scopeOf(here), connection, lookup);
    return {
      issues: issues.map(({ key, title, state, priority, assignee, url, workspace }) => ({
        key,
        title,
        state,
        priority,
        assignee,
        url,
        ...(workspace ? { hasWorkspace: true } : {}),
      })),
    };
  },

  "issues.get": async (input: Input, here: Here) => {
    const { connection, issue, target } = await issueOf(input, here);
    const now = await prepareTrackerIssue(scopeOf(here), connection, target);
    return {
      key: issue.key,
      url: issue.url,
      project: now.project,
      title: now.title,
      description: now.description,
      priority: now.priority,
      assignee: issue.assignee,
      state: issue.state,
      types: now.types.map(({ name }) => name),
      states: now.workflow?.options.map(({ to }) => to) ?? [],
    };
  },

  "issues.save": async (input: Input, here: Here) => {
    const scope = scopeOf(here);
    const making = !text(input.key);
    const project = text(input.project).toUpperCase();
    if (making && (!project || !text(input.title)))
      throw new Error("To make an issue, give its project and title. To change one, give its key.");
    const { connection, target } = making
      ? {
          connection: await connectionOf(input, here),
          target: { kind: "create", key: project } satisfies ExternalIssueTarget,
        }
      : await issueOf(input, here);
    const now = await prepareTrackerIssue(scope, connection, target);
    const state = text(input.state);
    const step =
      state &&
      named(
        (now.workflow?.options ?? []).map(({ id, to }) => ({ id, name: to })),
        state,
        "state it can go to,",
      );
    if (making && state)
      throw new Error("A new issue starts in its first state. Change it afterwards.");
    const wanted = text(input.issueType);
    const type = wanted ? named(now.types, wanted, "type") : making ? now.types[0] : undefined;
    const change = {
      target,
      revision: now.revision,
      ticket: now.ticket,
      title: text(input.title) || now.title,
      description: has(input, "description") ? text(input.description) : now.description,
      priority: has(input, "priority") ? Number(input.priority) : now.priority,
      issueType: type?.id ?? null,
      ...(step ? { transitionId: step.id } : {}),
    };
    await needAgreement(
      [change.title, change.description ?? "", step ? `Moves to ${step.name}.` : ""]
        .filter(Boolean)
        .join("\n\n"),
      making
        ? `Make this issue in ${NAMES[connection.provider]} ${now.project}?`
        : `Change ${target.key} in ${NAMES[connection.provider]}?`,
    );
    return { key: await saveTrackerIssue(scope, connection, change), saved: true };
  },
};
