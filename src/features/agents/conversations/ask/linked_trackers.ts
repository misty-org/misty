// Adapted from T3 Code 3230a8a3 apps/server/src/{issue,pullRequest}/linkedThreads.ts.
// MIT © 2026 T3 Tools Inc. Metadata and relations only. The local index holds
// no titles, bodies, provider credentials, local paths or draft contents.
import {
  readAPIAccountId,
  readAPISessionGeneration,
  isAPISessionTransitioning,
} from "@/api/client/session";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import {
  readDeviceState,
  updateDeviceState,
} from "@/features/agents/context-panel/folders/device_state";
import { spaceProjects } from "@/features/agents/spaces-gateway/spaces_gateway";
import { agentThreadPath } from "@/features/agents/channel-threads/thread_route";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { openLinkedTracker } from "./linked_tracker_route";
import {
  type TrackerQuery,
  type TrackerRelation,
  type TrackerThread,
  identifier,
  itemKey,
  relationKey,
  threadKey,
  trackerRepository,
  validRows,
  validThread,
} from "./linked_tracker_keys";

function denied(): never {
  throw new Error("This private link is unavailable. Check your project and thread access.");
}
export function trackerOwner(spaceId: string) {
  const account = readAPIAccountId();
  const profile = currentProfile().id;
  const window = currentWindowId();
  const session = readAPISessionGeneration();
  const current = () =>
    !isAPISessionTransitioning() &&
    account === readAPIAccountId() &&
    account === agentAccountId() &&
    currentProfile().id === profile &&
    currentWindowId() === window &&
    session === readAPISessionGeneration() &&
    spaceWindow().spaceId === spaceId;
  if (!identifier(spaceId) || !identifier(account) || !identifier(profile) || !window || !current())
    return;
  return {
    spaceId,
    account,
    current,
    lifetime: JSON.stringify([window, session]),
    scope: "tracker-links.v1:" + JSON.stringify([account, profile, spaceId]),
  };
}
type Owner = NonNullable<ReturnType<typeof trackerOwner>>;
export type LinkCommand = { kind: "link" | "unlink" | "open"; id: string };
type LinkDocument = { links: TrackerRelation[] };
type LinkRow = { id: string; label: string; detail: string };
export type LinkView = { linked: LinkRow[]; available: LinkRow[] };

export async function privateTrackerLinks(
  owner: Owner,
  query: TrackerQuery,
  active: () => boolean,
  command?: LinkCommand,
): Promise<LinkView> {
  const { spaceId, scope } = owner;
  function check() {
    if (!active() || !owner.current()) denied();
  }
  check();
  const { projectId } = query;
  if (!identifier(projectId)) denied();
  const { projects } = await spaceProjects(spaceId);
  check();
  const matches = projects.filter((p) => p.id === projectId);
  const project = matches[0];
  if (
    matches.length !== 1 ||
    !project ||
    project.space_id !== spaceId ||
    project.archived_at ||
    (project.role !== "member" && project.role !== "admin")
  )
    denied();
  const repository = trackerRepository(project.repository_url);
  if (!repository) denied();
  const sameRepo = (name: string) => name.toLowerCase() === repository.toLowerCase();
  const forward = "kind" in query;
  if (forward ? !sameRepo(query.repository) : !validThread(query)) denied();
  const { listLocalAgentDraftTargets } = await import("./local_agent_draft");
  check();
  const targets = await listLocalAgentDraftTargets(spaceId, projectId);
  check();
  const eligible = new Map<string, { ref: TrackerThread; row: LinkRow }>();
  for (const target of targets) {
    const { agentId, channelId, threadId } = target;
    const ref = { projectId, agentId, channelId, threadId };
    if (target.spaceId !== spaceId || !validThread(ref)) denied();
    const id = threadKey(ref);
    if (eligible.has(id)) denied();
    eligible.set(id, { ref, row: { id, label: target.threadName, detail: target.agentName } });
  }
  if (!forward && !eligible.has(threadKey(query))) denied();
  const visible = (all: TrackerRelation[]) =>
    all.filter(
      (row) =>
        row.projectId === projectId &&
        sameRepo(row.repository) &&
        eligible.has(threadKey(row)) &&
        (forward ? itemKey(query) === itemKey(row) : threadKey(query) === threadKey(row)),
    );
  const idFor = (row: TrackerRelation) => (forward ? threadKey(row) : itemKey(row));
  const record = await readDeviceState<LinkDocument>(scope);
  let saved = record === null ? [] : validRows(record.links);
  check();
  if (command) {
    const linked = visible(saved).find((row) => idFor(row) === command.id);
    if (command.kind === "open") {
      if (!linked) denied();
      if (forward)
        requestOpenRoute(agentThreadPath(spaceId, linked.channelId, linked.threadId), true);
      else openLinkedTracker(linked, spaceId, owner.account, owner.current);
    } else {
      const add = command.kind === "link";
      const ref = eligible.get(command.id)?.ref;
      const row = add && forward && ref ? { ...query, ...ref } : linked;
      if (!row || (add && (!forward || !ref || linked))) denied();
      const updated = await updateDeviceState<LinkDocument>(
        scope,
        () => ({ links: [] }),
        (before) => {
          check();
          const rows = validRows(before.links);
          const key = relationKey(row);
          const found = rows.some((r) => relationKey(r) === key);
          if (add === found) return before;
          return {
            links: add ? validRows([...rows, row]) : rows.filter((r) => relationKey(r) !== key),
          };
        },
      );
      check();
      saved = validRows(updated.links);
    }
  }
  const linked = visible(saved).map((row): LinkRow => {
    const id = idFor(row);
    if (forward) return eligible.get(id)!.row;
    const label =
      row.kind === "issue"
        ? "Issue"
        : repository.startsWith("gitlab.com/")
          ? "Merge request"
          : "Pull request";
    return { id, label: label + " #" + row.number, detail: repository };
  });
  const selected = new Set(linked.map((row) => row.id));
  return {
    linked,
    available: forward
      ? [...eligible.values()].map((e) => e.row).filter((row) => !selected.has(row.id))
      : [],
  };
}
