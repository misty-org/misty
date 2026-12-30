import type { BuildThread } from "./build_threads";

export type HistorySort = "updated" | "created_desc" | "created_asc" | "title" | "repo" | "engine";
export type HistoryStatus = "all" | "active" | "archived" | "pinned" | "automations";

export interface HistoryFilter {
  query: string;
  status: HistoryStatus;
  label: string;
  repo: string;
  host: string;
  sortBy: HistorySort;
}

export const everyChat: HistoryFilter = {
  query: "",
  status: "all",
  label: "all",
  repo: "all",
  host: "all",
  sortBy: "updated",
};

export const historyStatuses: ReadonlyArray<{ value: HistoryStatus; label: string }> = [
  { value: "all", label: "All status" },
  { value: "active", label: "Active" },
  { value: "pinned", label: "Pinned" },
  { value: "archived", label: "Archived" },
  { value: "automations", label: "From automations" },
];

export const historySorts: ReadonlyArray<{ value: HistorySort; label: string }> = [
  { value: "updated", label: "Last updated" },
  { value: "created_desc", label: "Newest created" },
  { value: "created_asc", label: "Oldest created" },
  { value: "title", label: "Title (A–Z)" },
  { value: "repo", label: "Repository" },
  { value: "engine", label: "Engine" },
];

export function repoNameOf(thread: BuildThread): string {
  return thread.folderName || thread.folderPath.split(/[\\/]/).filter(Boolean).pop() || "Folder";
}

export function hostNameOf(thread: BuildThread): string {
  return thread.hostDeviceName || (thread.remoteOnly ? "Remote host" : "This computer");
}

function fits(thread: BuildThread, filter: HistoryFilter, words: string): boolean {
  const { status, label, repo, host } = filter;
  if ((status === "automations") !== (thread.origin === "automation")) return false;
  if (status === "active" && thread.archived) return false;
  if (status === "archived" && !thread.archived) return false;
  if (status === "pinned" && !thread.pinned) return false;
  if (label !== "all" && !(thread.labels ?? []).some((item) => item.id === label)) return false;
  if (repo !== "all" && repoNameOf(thread) !== repo) return false;
  if (host !== "all" && hostNameOf(thread) !== host) return false;
  if (!words) return true;
  return [
    thread.title,
    repoNameOf(thread),
    thread.worktreeBranch ?? "",
    hostNameOf(thread),
    thread.engine ?? "",
    ...(thread.labels ?? []).map((item) => item.name),
  ]
    .join(" ")
    .toLowerCase()
    .includes(words);
}

/** The chats a filter lets through, in the order it asks for. */
export function filterHistory(
  threads: readonly BuildThread[],
  filter: HistoryFilter,
): BuildThread[] {
  const words = filter.query.trim().toLowerCase();
  const { sortBy } = filter;
  return threads
    .filter((thread) => fits(thread, filter, words))
    .sort((a, b) => {
      if (sortBy === "created_desc") return b.createdAt - a.createdAt;
      if (sortBy === "created_asc") return a.createdAt - b.createdAt;
      if (sortBy === "title") return a.title.localeCompare(b.title);
      if (sortBy === "repo") {
        return repoNameOf(a).localeCompare(repoNameOf(b)) || b.updatedAt - a.updatedAt;
      }
      if (sortBy === "engine") {
        return (a.engine ?? "").localeCompare(b.engine ?? "") || b.updatedAt - a.updatedAt;
      }
      return b.updatedAt - a.updatedAt;
    });
}
