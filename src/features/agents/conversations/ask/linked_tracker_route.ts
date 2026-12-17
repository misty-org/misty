import { requestOpenRoute } from "@/shared/lib/open_route";
import { type TrackerItem, trackerRepository, trackerUrl } from "./linked_tracker_keys";

// Only a verified user action may request the detail lookup. Keep the
// repository, agent and thread out of URLs, history and shared settings.
const pending = new Map<
  string,
  { item: TrackerItem; space: string; account: string; current(): boolean }
>();
export function openLinkedTracker(
  item: TrackerItem,
  space: string,
  account: string,
  current: () => boolean,
) {
  const id = crypto.randomUUID();
  const surface = item.kind === "issue" ? "issues" : "prs";
  pending.set(id, {
    item: {
      projectId: item.projectId,
      kind: item.kind,
      number: item.number,
      repository: item.repository,
    },
    space,
    account,
    current,
  });
  window.setTimeout(() => pending.delete(id), 30_000);
  const query = new URLSearchParams({ project: item.projectId, surface, linkedItem: id });
  requestOpenRoute("/spaces/" + encodeURIComponent(space) + "/tasks?" + query, true);
}

export function takeLinkedTracker(
  id: string,
  space: string,
  surface: string | null,
  project: {
    id: string;
    space_id?: string;
    role?: string;
    archived_at?: string | null;
    repository_url?: string;
  },
) {
  const request = pending.get(id);
  pending.delete(id);
  if (
    !request ||
    !request.current() ||
    request.space !== space ||
    !project.repository_url ||
    project.space_id !== space ||
    project.archived_at ||
    (project.role !== "admin" && project.role !== "member") ||
    project.id !== request.item.projectId ||
    surface !== (request.item.kind === "issue" ? "issues" : "prs") ||
    trackerRepository(project.repository_url)?.toLowerCase() !==
      request.item.repository.toLowerCase()
  )
    return;
  return {
    projectId: project.id,
    url: trackerUrl(request.item),
    number: request.item.number,
    filter: "all" as const,
    tracker: { account: request.account, remote: project.repository_url },
  };
}
