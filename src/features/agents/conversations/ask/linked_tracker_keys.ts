// T3 Code 3230a8a3 threadIssueKeysEqual and threadPullRequestKeysEqual,
// narrowed to linked GitHub and GitLab repositories. MIT, see NOTICE.
export type TrackerKind = "issue" | "pr";
export type TrackerItem = {
  projectId: string;
  kind: TrackerKind;
  number: number;
  repository: string;
};
export type TrackerThread = {
  projectId: string;
  channelId: string;
  agentId: string;
  threadId: string;
};
export type TrackerQuery = TrackerItem | TrackerThread;
export type TrackerRelation = TrackerItem & TrackerThread;

export function identifier(value: unknown): value is string {
  return (
    typeof value === "string" && !!value && value.length <= 256 && !/[\s\p{Cc}\p{Cf}]/u.test(value)
  );
}

export function trackerRepository(remote?: string) {
  if (!remote || remote.length > 512) return;
  const parts =
    /^(?:(?:https:\/\/|ssh:\/\/git@)(github\.com|gitlab\.com)\/|git@(github\.com|gitlab\.com):)([a-z\d._/-]+)$/i.exec(
      remote,
    );
  if (!parts) return;
  const host = (parts[1] ?? parts[2])!.toLowerCase();
  const path = parts[3]!.replace(/\/$/, "").replace(/\.git$/i, "");
  const names = path.split("/");
  if (
    names.length < 2 ||
    (host === "github.com" && names.length !== 2) ||
    names.some((name) => !name || /^\.{1,2}$|^-/.test(name))
  )
    return;
  return host + "/" + path;
}

export function trackerUrl(item: TrackerItem) {
  const suffix = item.repository.startsWith("gitlab.com/")
    ? item.kind === "issue"
      ? "/-/issues/"
      : "/-/merge_requests/"
    : item.kind === "issue"
      ? "/issues/"
      : "/pull/";
  return "https://" + item.repository + suffix + item.number;
}

export function trackerItem(
  projectId: string | undefined,
  kind: TrackerKind,
  url: string,
  number: number,
): TrackerItem | undefined {
  if (!identifier(projectId) || !Number.isSafeInteger(number) || number < 1) return;
  const repository = trackerRepository(
    url.replace(/(?:\/-)?\/(?:issues|pull|merge_requests)\/\d+$/, ""),
  );
  if (!repository) return;
  const item = { projectId, kind, number, repository };
  if (trackerUrl(item) === url) return item;
}

export const threadKey = (item: TrackerThread) =>
  JSON.stringify([item.projectId, item.agentId, item.channelId, item.threadId]);
export const itemKey = (item: TrackerItem) =>
  JSON.stringify([item.projectId, item.repository.toLowerCase(), item.kind, item.number]);
export const relationKey = (item: TrackerRelation) =>
  JSON.stringify([itemKey(item), threadKey(item)]);

export function validThread(item: TrackerThread) {
  return [item.projectId, item.agentId, item.channelId, item.threadId].every(identifier);
}

export function validRows(state: unknown): TrackerRelation[] {
  if (
    !Array.isArray(state) ||
    state.length > 1000 ||
    state.some(
      (row) =>
        !row ||
        Object.keys(row).length !== 7 ||
        !validThread(row) ||
        (row.kind !== "issue" && row.kind !== "pr") ||
        typeof row.repository !== "string" ||
        trackerRepository("https://" + row.repository) !== row.repository ||
        !Number.isSafeInteger(row.number) ||
        row.number < 1,
    ) ||
    new Set(state.map(relationKey)).size !== state.length
  )
    throw Error("The saved links are unavailable.");
  return state;
}
