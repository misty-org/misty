import type {
  ExternalIssueChange,
  ExternalIssueSnapshot,
  ExternalIssueTarget,
  ExternalTrackerIssue,
  ExternalTrackerProvider,
} from "@misty-ui/desktop";
import type { trackerLookup } from "@misty/core/git/trackerReferences";
import {
  isSavedIssue,
  trackedIssues,
  validSnapshot,
  type TrackerStatus,
} from "@misty/core/git/trackerReferences";
import { invoke } from "@api/native/invoke";
import { linkedTrackerWorkspace } from "./catalog";
import { validateRequiredJiraFields } from "./jiraHelpers";
import { digest } from "./workspaceRecoveryHelpers";

type Connected = TrackerStatus & { connectionId: string };
type FoundRow = Omit<ExternalTrackerIssue, "trackerRef" | "linked"> & {
  provider: ExternalTrackerProvider;
  id: string;
};

/** Who is signed in to a tracker here, for one Space or profile. */
export async function readTracker(scope: string, provider: ExternalTrackerProvider) {
  const statuses = await invoke<TrackerStatus[]>("repo_issue_tracker_status", { scope });
  const status = statuses.find((row) => row.provider === provider);
  if (!status || (status.connected && (!status.connectionId || !status.siteUrl))) throw new Error();
  return status;
}

export const isConnected = (status: TrackerStatus): status is Connected =>
  status.connected && !!status.connectionId;
export const sameConnection = (now: TrackerStatus, before: TrackerStatus) =>
  now.connected && now.connectionId === before.connectionId && now.siteUrl === before.siteUrl;

/** The issues a search finds, with the workspace each one has here. */
export async function findTrackerIssues(
  scope: string,
  connection: Connected,
  { query, match }: NonNullable<ReturnType<typeof trackerLookup>>,
) {
  const { provider, connectionId } = connection;
  const rows = await invoke<FoundRow[]>("repo_issue_tracker_search", {
    scope,
    provider,
    connectionId,
    query,
    limit: 50,
  });
  return Promise.all(
    trackedIssues(rows, connection, match).map(async ({ id, ...entry }) => {
      const trackerRef = await digest(JSON.stringify([scope, provider, id, entry.url]));
      return { ...entry, id, trackerRef, workspace: linkedTrackerWorkspace(scope, trackerRef) };
    }),
  );
}

export async function prepareTrackerIssue(
  scope: string,
  { provider, connectionId }: Connected,
  target: ExternalIssueTarget,
) {
  const snapshot = await invoke<ExternalIssueSnapshot>("repo_issue_tracker_prepare", {
    scope,
    provider,
    connectionId,
    target,
  });
  if (!validSnapshot(provider, target, snapshot)) throw Error("Invalid issue");
  return snapshot;
}

/** Saves a change with the sign-in it was started with. `allowed` stops it when the page that asked has moved on. */
export async function saveTrackerIssue(
  scope: string,
  connection: Connected,
  change: ExternalIssueChange,
  allowed: () => void = () => undefined,
) {
  const { provider, connectionId } = connection;
  if (provider === "jira" && change.target.kind === "create") {
    const check = validateRequiredJiraFields(
      [{ key: "title", name: "Summary", required: true, type: "string" }],
      { title: change.title },
    );
    if (!check.valid) throw Error(check.missing.map((item) => item.message).join(" "));
  }
  const latest = await readTracker(scope, provider);
  allowed();
  if (!sameConnection(latest, connection)) throw Error("The tracker connection changed.");
  const key = await invoke<string>("repo_issue_tracker_apply", {
    scope,
    provider,
    connectionId,
    change,
  });
  allowed();
  if (!isSavedIssue(key, change, connection)) throw Error("Invalid issue");
  return key;
}
