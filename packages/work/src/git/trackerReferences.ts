import type {
  ExternalIssueChange,
  ExternalIssueSnapshot,
  ExternalIssueTarget,
  ExternalTrackerIssue,
  ExternalTrackerProvider,
} from "@misty-ui/shared/review";

export interface TrackerStatus {
  provider: ExternalTrackerProvider;
  connected: boolean;
  siteUrl: string | null;
  accountName: string | null;
  connectionId: string | null;
}
const linearKey = /^(?=[A-Za-z0-9_]*[A-Za-z])[A-Za-z0-9][A-Za-z0-9_]*-\d+$/;
const jiraKey = /^[A-Za-z][A-Za-z0-9_]*-\d+$/;
const site = /^https:\/\/[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.atlassian\.net$/i;
export const validJiraSite = (value: string) => site.test(value.replace(/\/$/, ""));
/** What went wrong with a tracker, in words that give nothing of the account away. */
export const trackerProblems = {
  connection: "Couldn’t read the connection. Check your account and try again.",
  lookup: "Use an issue key, a title or a link from this tracker.",
  search: "Couldn’t find issues. Check your connection or try a different search.",
  changed: "The tracker connection changed. Check your account and search again.",
};
type Reference = { key: string; url?: string };

function reference(value: string, connection: TrackerStatus): Reference | undefined {
  const linear = connection.provider === "linear";
  if ((linear ? linearKey : jiraKey).test(value)) return { key: value.toUpperCase() };
  if (!/^https:\/\//i.test(value) || /[\\\s]/.test(value)) return;
  let parsed: URL;
  try {
    parsed = new URL(value);
  } catch {
    return;
  }
  if (parsed.username || parsed.password || parsed.port || parsed.origin !== connection.siteUrl)
    return;
  if (linear) {
    if (parsed.origin !== "https://linear.app") return;
    const match = parsed.pathname.match(/^\/([a-z\d_-]+)\/issue\/([^/]+)(?:\/|$)/i);
    const [, team, issue] = match ?? [];
    if (!team || !issue || !linearKey.test(issue)) return;
    const key = issue.toUpperCase();
    return { key, url: parsed.origin + "/" + team.toLowerCase() + "/issue/" + key };
  }
  if (!site.test(parsed.origin)) return;
  const path = parsed.pathname;
  const key = (
    path.match(
      /^\/(?:jira\/)?(?:browse|issues|servicedesk\/customer\/portal\/\d+)\/([^/]+)\/*$/i,
    )?.[1] ??
    path.match(
      /^\/(?:jira\/[^/]+\/[^/]+\/)?projects\/[^/]+\/(?:issues|queues\/(?:custom\/\d+|issue))\/([^/]+)\/*$/i,
    )?.[1] ??
    (/^\/(?:jira\/|issues(?:\/|$)|projects\/)/i.test(path)
      ? parsed.searchParams.get("selectedIssue")
      : null)
  )?.toUpperCase();
  return key && jiraKey.test(key) ? { key, url: parsed.origin + "/browse/" + key } : undefined;
}

export function trackerLookup(input: string, connection: TrackerStatus) {
  const value = input.trim();
  const match = reference(value, connection);
  if (!match && (/^[\w.+-]+:|^\/\/|https?:\/\//i.test(value) || value.length > 512)) return;
  return { query: match?.key ?? value, match };
}

export function trackedIssues(
  rows: (Omit<ExternalTrackerIssue, "trackerRef" | "linked"> & {
    provider: ExternalTrackerProvider;
    id: string;
  })[],
  connection: TrackerStatus,
  match?: Reference,
): (Omit<ExternalTrackerIssue, "trackerRef" | "linked"> & { id: string })[] {
  const seen = new Set<string>();
  return rows.flatMap((row) => {
    if (row.provider !== connection.provider || !row.id || !row.title.trim()) return [];
    const ref = reference(row.url, connection);
    if (!ref?.url || ref.key !== row.key.toUpperCase() || seen.has(ref.url)) return [];
    if (match && (match.key !== ref.key || (match.url && match.url !== ref.url))) return [];
    seen.add(ref.url);
    return [
      {
        id: row.id,
        key: ref.key,
        url: ref.url,
        title: row.title,
        state: row.state,
        description: row.description,
        assignee: row.assignee,
        priority: row.priority,
      },
    ];
  });
}

/** What starting a workspace on an issue calls it. */
export const issueWorkspaceName = ({ key, title }: Pick<ExternalTrackerIssue, "key" | "title">) =>
  (key + " " + title.replace(/\s+/g, " ")).slice(0, 80).trim();

function validWorkflow(snapshot: ExternalIssueSnapshot, editing: boolean) {
  const flow = snapshot.workflow;
  if (flow == null) return true; // Older hosts still support ordinary text edits.
  const name = (v: string) => typeof v === "string" && !!v.trim() && v.length <= 512;
  const id = (v: string) => typeof v === "string" && /^[A-Za-z0-9-]{1,128}$/.test(v);
  return (
    editing &&
    id(flow.id) &&
    name(flow.name) &&
    Array.isArray(flow.options) &&
    flow.options.length <= 400 &&
    flow.options.every(
      (row) =>
        row && id(row.id) && id(row.toId) && row.toId !== flow.id && name(row.name) && name(row.to),
    ) &&
    new Set(flow.options.map((row) => row.id)).size === flow.options.length
  );
}

/** Whether what a tracker said about an issue can be edited from. */
export const validSnapshot = (
  provider: ExternalTrackerProvider,
  target: ExternalIssueTarget,
  snapshot: ExternalIssueSnapshot,
) =>
  !!snapshot.ticket &&
  !!snapshot.revision &&
  !!snapshot.viewer &&
  !!snapshot.project &&
  validWorkflow(snapshot, target.kind === "edit") &&
  Array.isArray(snapshot.types) &&
  typeof snapshot.title === "string" &&
  (snapshot.description === null || typeof snapshot.description === "string") &&
  (provider === "linear"
    ? Number.isInteger(snapshot.priority) && snapshot.types.length === 0
    : snapshot.priority === null && (target.kind !== "create" || !!snapshot.types.length));

/** Whether a saved issue is the one that was changed, or one of the project it was made in. */
export const isSavedIssue = (
  key: unknown,
  { target }: Pick<ExternalIssueChange, "target">,
  connection: TrackerStatus,
): key is string =>
  typeof key === "string" &&
  !!trackerLookup(key, connection)?.match &&
  (target.kind === "edit" ? target.key === key : key.startsWith(target.key + "-"));
