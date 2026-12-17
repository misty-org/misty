// Adapted from Orca src/shared/{linear/links,jira/jira-issue-url}.ts. MIT, see NOTICE.
import type { ExternalTrackerIssue, ExternalTrackerProvider } from "@misty/ui";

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
    if (!match || !linearKey.test(match[2])) return;
    const key = match[2].toUpperCase();
    return { key, url: parsed.origin + "/" + match[1].toLowerCase() + "/issue/" + key };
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
