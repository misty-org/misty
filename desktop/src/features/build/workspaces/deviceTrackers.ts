import { externalIssueWords, type ExternalTrackerProvider } from "@misty-ui/shared/review";
import { trackerLookup, trackerProblems } from "@misty/core/git/trackerReferences";
import type { TrackerRequests } from "@misty/core/git/trackerRequests";
import { Refused } from "@misty/agent-kit/host/refused";
import type { Owner } from "./openWorkspace";
import {
  findTrackerIssues,
  isConnected,
  prepareTrackerIssue,
  readTracker,
  saveTrackerIssue,
} from "./trackerConnection";

/** Says what failed the way the panel here does, without what the tracker answered. */
const orSay = <Answer>(work: Promise<Answer>, words: string) =>
  work.catch((error: unknown) => {
    throw error instanceof Refused ? error : new Refused(words);
  });

/** The sign-in a device started from. Nothing is asked with another one. */
async function connected(scope: string, tracker: ExternalTrackerProvider, connectionId: string) {
  const status = await orSay(readTracker(scope, tracker), trackerProblems.connection);
  if (!isConnected(status) || status.connectionId !== connectionId)
    throw new Refused(trackerProblems.changed);
  return status;
}

async function save(
  { scope }: Owner,
  { tracker, connectionId, change }: TrackerRequests["issues.create"]["args"],
) {
  const connection = await connected(scope, tracker, connectionId);
  const key = await orSay(
    saveTrackerIssue(scope, connection, change),
    externalIssueWords.unsure(tracker),
  );
  return { tracker, key };
}

/** What the owner's other devices can do with their Linear and Jira issues, through the sign-in on this computer. */
export const trackerAnswers: {
  [Op in keyof TrackerRequests]: (
    owner: Owner,
    args: TrackerRequests[Op]["args"],
  ) => Promise<TrackerRequests[Op]["answer"]>;
} = {
  "issues.list": async ({ scope }, { tracker, search }) => {
    if (!search)
      return {
        tracker,
        status: await orSay(readTracker(scope, tracker), trackerProblems.connection),
      };
    const connection = await connected(scope, tracker, search.connectionId);
    const lookup = trackerLookup(search.query, connection);
    if (!lookup) throw new Refused(trackerProblems.lookup);
    const issues = await orSay(
      findTrackerIssues(scope, connection, lookup),
      trackerProblems.search,
    );
    return { tracker, issues };
  },
  "issues.get": async ({ scope }, { tracker, connectionId, target }) => {
    const connection = await connected(scope, tracker, connectionId);
    const snapshot = await orSay(
      prepareTrackerIssue(scope, connection, target),
      externalIssueWords.unread(tracker, target.kind === "create"),
    );
    return { tracker, snapshot };
  },
  "issues.create": save,
  "items.update": save,
};
