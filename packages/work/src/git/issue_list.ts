import type { ForgeIssue } from "./repository_types";

export type IssueStateFilter = "open" | "closed" | "all";
export type IssueSort = "newest" | "updated" | "oldest";

export const issueStates: Record<IssueStateFilter, string> = {
  open: "Open",
  closed: "Closed",
  all: "All",
};
export const issueSorts: Record<IssueSort, string> = {
  newest: "Newest",
  updated: "Recently updated",
  oldest: "Oldest",
};

export interface IssueSearch {
  query: string;
  sort: IssueSort;
  /** Empty for every one. */
  label: string;
  author: string;
}
export const everyIssue: IssueSearch = { query: "", sort: "newest", label: "", author: "" };
export const narrowsIssues = ({ query, label, author }: IssueSearch) =>
  Boolean(query || label || author);

/** Each name once, whatever its case, in order. */
function namesIn(names: string[]) {
  const seen = new Map<string, string>();
  for (const name of names)
    if (name && !seen.has(name.toLowerCase())) seen.set(name.toLowerCase(), name);
  return [...seen.values()].sort((a, b) => a.localeCompare(b));
}
export const issueLabels = (issues: readonly ForgeIssue[]) =>
  [...new Set(issues.flatMap((issue) => issue.labels))]
    .filter(Boolean)
    .sort((a, b) => a.localeCompare(b));
export const issueAuthors = (issues: readonly ForgeIssue[]) =>
  namesIn(issues.map((issue) => issue.author));

/** The issues a search finds, in the order it asks for. */
export function shownIssues(
  issues: readonly ForgeIssue[],
  { query, sort, label, author }: IssueSearch,
) {
  const q = query.trim().toLowerCase();
  const found = issues.filter((item) => {
    if (label && !item.labels.includes(label)) return false;
    if (author && item.author.toLowerCase() !== author.toLowerCase()) return false;
    if (!q) return true;
    if (/^#\d+$/.test(q)) return String(item.number) === q.slice(1);
    return (
      item.title.toLowerCase().includes(q) ||
      String(item.number).includes(q) ||
      item.author.toLowerCase().includes(q) ||
      item.labels.some((name) => name.toLowerCase().includes(q)) ||
      item.assignees?.some((login) => login.toLowerCase().includes(q)) ||
      (item.body ?? "").toLowerCase().includes(q)
    );
  });
  const changed = (item: ForgeIssue) => Date.parse(item.updatedAt || item.createdAt || "") || 0;
  return found.sort((a, b) => {
    if (sort === "oldest") return a.number - b.number;
    if (sort === "updated") return changed(b) - changed(a) || b.number - a.number;
    return b.number - a.number;
  });
}
