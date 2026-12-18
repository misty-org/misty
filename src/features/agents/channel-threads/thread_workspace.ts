// T3 Code ThreadWorkspaceService.ts and state/threadWorkspace.ts, 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import type { ThreadWorkspaceOption, ThreadWorkspaceReview, ThreadProjectReview } from "@misty/ui";
import { currentProfile, currentWindowId } from "@/features/app-windows";
import { readDeviceState } from "@/features/settings";
import {
  spacesGateway,
  spaceProjects,
  type SpaceProjectSummary,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import { pickPaths } from "@/shared/lib/file_pick";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { invoke } from "@/native/invoke";
import {
  checkPrivateThread,
  checkedTitle,
  refreshPrivateThread,
  type PrivateThreadTarget,
} from "./private_thread_actions";
import { threadAPI } from "./thread_api";
import { useThreadStore, type ThreadEntry } from "./thread_store";
import type { AgentThreadRow } from "./thread_types";

type Destination =
  | { kind: "scratch" }
  | { kind: "project"; projectId: string; folder: string }
  | { kind: "directory"; folder: string };
type Snapshot = { revision: string; target: Destination };
type Choice = { target: Destination; revision?: number; generation?: number };
const scratchLabel = "Thread folder";

function projectName(value: string) {
  try {
    return Array.from(value).length <= 80 && !/[\\/]/.test(value) && checkedTitle(value) === value;
  } catch {
    return false;
  }
}

export async function openPromotedProject(input: PrivateThreadTarget, projectId: string) {
  const { account, place } = input;
  const { spaceId, channelId, threadId } = place;
  const { here } = await refreshPrivateThread(input);
  const guard = () => {
    const current = checkPrivateThread(input);
    const state = spacesGateway.get().store.getState();
    const spaces = state.spaces.filter((s) => s.id === spaceId);
    if (
      !projectId ||
      current.here !== here ||
      current.row.promoted_project_id !== projectId ||
      !state.snapshotReady ||
      state.referenceOnly ||
      spaces.length !== 1 ||
      !spaces[0].is_personal ||
      spaces[0].owner_user_id !== account
    )
      throw Error();
  };
  guard();
  const { signal } = new AbortController();
  const { threads } = await threadAPI.list(spaceId, channelId, undefined, signal);
  guard();
  const rows = threads.filter((t) => t.id === threadId);
  if (
    rows.length !== 1 ||
    rows[0].promoted_project_id !== projectId ||
    !movableThread(rows[0], account) ||
    rows[0].space_id !== spaceId ||
    rows[0].conversation_id !== channelId
  )
    throw Error();
  const { projects } = await spaceProjects(spaceId, signal);
  guard();
  const matches = projects.filter((p) => p.id === projectId);
  const p = matches[0];
  if (
    matches.length !== 1 ||
    p.archived_at ||
    p.space_id !== spaceId ||
    p.owner_user_id !== account ||
    (p.role !== "member" && p.role !== "admin")
  )
    throw Error();
  requestOpenRoute(
    `/spaces/${encodeURIComponent(spaceId)}/tasks?project=${encodeURIComponent(projectId)}`,
    true,
  );
}

function folderPath(folder: string) {
  return (
    typeof folder === "string" &&
    folder.trim() === folder &&
    /^(?:\/(?!\/)|[a-zA-Z]:[\\/])/.test(folder) &&
    !/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(folder) &&
    !folder.split(/[\\/]/).some((piece) => piece === "." || piece === "..")
  );
}
function same(first: Destination, second: Destination) {
  if (first.kind === "scratch" || second.kind === "scratch") return first.kind === second.kind;
  return (
    first.folder === second.folder &&
    (first.kind === "directory"
      ? second.kind === "directory"
      : second.kind === "project" && first.projectId === second.projectId)
  );
}
function valid(snapshot: Snapshot) {
  const target = snapshot.target;
  return (
    typeof snapshot.revision === "string" &&
    !!snapshot.revision &&
    (target.kind === "scratch" ||
      (folderPath(target.folder) &&
        (target.kind === "directory" ||
          (target.kind === "project" &&
            typeof target.projectId === "string" &&
            !!target.projectId))))
  );
}
export function idleWorkspace(entry?: ThreadEntry) {
  return (
    !!entry?.loaded &&
    !entry.error &&
    !entry.pending.length &&
    !entry.queue.length &&
    !Object.keys(entry.live).length
  );
}
export function workspaceTurnIdle(row: AgentThreadRow) {
  return !row.lease_user_id && !row.run_message_id && !row.active_turn_id && row.queued === 0;
}
export function movableThread(row: AgentThreadRow, account: string) {
  return (
    !row.conversation_id.startsWith("personal_agent_") &&
    !row.importing &&
    !row.imported &&
    row.maker_user_id === account &&
    Array.isArray(row.members) &&
    row.members.every((id) => id === account) &&
    (!("environment_revision" in row) || row.environment_revision === 0) &&
    Number.isSafeInteger(row.last_seq) &&
    row.last_seq >= 0 &&
    Number.isSafeInteger(row.session_version) &&
    row.session_version >= 0
  );
}

// Pin the request to the active pane and computer before opening the dialog.
// No thread title, prompt or folder path is sent with the Space reads.
export function reviewThreadWorkspace(input: PrivateThreadTarget, deviceId: string) {
  const { account, place } = input;
  const { spaceId, channelId, threadId, agentId } = place;
  const { row, here, engine } = checkPrivateThread(input);
  if (deviceId !== here) throw Error();
  const pane = {
    account,
    profile: currentProfile().id,
    windowId: currentWindowId(),
    spaceId,
    channelId,
    threadId,
    agentId,
    deviceId: here,
    lastSeq: row.last_seq,
    sessionVersion: row.session_version,
  };
  const availableHere = (live: AgentThreadRow) =>
    movableThread(live, account) &&
    workspaceTurnIdle(live) &&
    live.id === threadId &&
    live.conversation_id === channelId &&
    live.space_id === spaceId;
  const guard = (signal?: AbortSignal) => {
    signal?.throwIfAborted();
    const live = checkPrivateThread(input);
    const local = useThreadStore.getState().threads[threadId];
    const state = spacesGateway.get().store.getState();
    const spaces = state.spaces.filter((space) => space.id === spaceId);
    if (
      !pane.profile ||
      !pane.windowId ||
      pane.profile !== currentProfile().id ||
      pane.windowId !== currentWindowId() ||
      live.here !== here ||
      live.engine !== engine ||
      !state.snapshotReady ||
      state.referenceOnly ||
      spaces.length !== 1 ||
      spaces[0].is_personal !== true ||
      spaces[0].owner_user_id !== account ||
      !availableHere(live.row) ||
      live.row.last_seq !== pane.lastSeq ||
      live.row.session_version !== pane.sessionVersion ||
      !idleWorkspace(local) ||
      local.place.threadId !== threadId ||
      local.place.channelId !== channelId ||
      local.place.spaceId !== spaceId ||
      local.place.agentId !== agentId ||
      local.place.projectId !== place.projectId
    )
      throw Error();
  };
  guard();
  const verify = async (signal: AbortSignal) => {
    guard(signal);
    const archived = await readDeviceState<{
      threads?: { id?: string; conversation_id?: string }[];
    }>("thread-archive.v1:" + JSON.stringify([account, pane.profile, spaceId, true])).catch(() => ({
      state: null,
    }));
    guard(signal);
    if (
      Array.isArray(archived.state?.threads) &&
      archived.state.threads.some(
        (item) => item?.id === threadId && item?.conversation_id === channelId,
      )
    )
      throw Error("Restore this archived thread before moving or promoting it.");
    await refreshPrivateThread(input);
    guard(signal);
    const listed = await threadAPI.list(spaceId, channelId, undefined, signal);
    guard(signal);
    const rows = listed.threads.filter((item) => item.id === threadId);
    if (rows.length !== 1 || !availableHere(rows[0])) throw Error();
    return rows[0];
  };
  const linked = (id: string) =>
    spacesGateway.get().personalProjectFolder?.({ account, profile: pane.profile, spaceId }, id);
  const projects = async (signal: AbortSignal) => {
    guard(signal);
    const { projects } = await spaceProjects(spaceId, signal);
    guard(signal);
    const unique = new Map<string, SpaceProjectSummary | undefined>();
    for (const item of projects) unique.set(item.id, unique.has(item.id) ? undefined : item);
    return [...unique.values()].flatMap((item) => {
      if (
        !item?.id ||
        !item.name?.trim() ||
        item.space_id !== spaceId ||
        item.archived_at ||
        item.owner_user_id !== account ||
        !Number.isSafeInteger(item.revision) ||
        (item.role !== "member" && item.role !== "admin")
      )
        return [];
      const link = linked(item.id);
      if (!link || !folderPath(link.folder)) return [];
      return [
        {
          label: item.name,
          target: { kind: "project" as const, projectId: item.id, folder: link.folder },
          revision: item.revision,
          generation: link.generation,
        },
      ];
    });
  };
  const checkFolder = async (signal: AbortSignal, folder: string) => {
    guard(signal);
    if (!folderPath(folder)) throw Error();
    // This command verifies the existing root grant, including for non-Git folders.
    await invoke("host_git_info", { account, path: folder });
    guard(signal);
  };
  return async (
    signal: AbortSignal,
  ): Promise<ThreadWorkspaceReview & { promotion?: ThreadProjectReview }> => {
    // The lease release event doesn't include the final session version. Pin
    // the server's fresh baseline separately from the open pane's own stamp.
    const baseline = await verify(signal);
    if (baseline.last_seq < pane.lastSeq || baseline.session_version < pane.sessionVersion)
      throw Error();
    const owner = { ...pane, lastSeq: baseline.last_seq, sessionVersion: baseline.session_version };
    const read = async () => {
      guard(signal);
      const value = await invoke<Snapshot>("thread_workspace_read", { owner });
      guard(signal);
      if (!valid(value)) throw Error();
      return value;
    };
    const expected = await read();
    guard(signal);
    const choices = new Map<ThreadWorkspaceOption, Choice>();
    const option = (label: string, choice: Choice) => {
      const item: ThreadWorkspaceOption = {
        label,
        folder: choice.target.kind === "scratch" ? undefined : choice.target.folder,
      };
      choices.set(item, choice);
      return item;
    };
    const source = expected.target;
    const available = await projects(signal);
    guard(signal);
    const different = (path: string) => source.kind === "scratch" || source.folder !== path;
    let consumed = false;
    const unassigned = (value: AgentThreadRow) =>
      !place.projectId &&
      !input.agent.project_id &&
      !value.promoted_project_id &&
      value.title === baseline.title &&
      value.title_by === baseline.title_by;
    const promotion: ThreadProjectReview | undefined =
      source.kind === "scratch" && unassigned(baseline) && unassigned(row)
        ? {
            name: baseline.title && projectName(baseline.title) ? baseline.title : "",
            validName: projectName,
            async create(name) {
              if (consumed || !projectName(name)) throw Error();
              consumed = true;
              const latest = await verify(signal);
              if (
                !unassigned(latest) ||
                latest.last_seq !== owner.lastSeq ||
                latest.session_version !== owner.sessionVersion
              )
                throw Error();
              const current = await read();
              guard(signal);
              if (
                current.revision !== expected.revision ||
                current.target.kind !== "scratch" ||
                !unassigned(checkPrivateThread(input).row)
              )
                throw Error();
              const id = await invoke<string>("thread_workspace_promote", {
                owner,
                expected,
                name,
              });
              guard(signal);
              if (typeof id !== "string" || !/^[a-zA-Z0-9_-]{1,100}$/.test(id)) throw Error();
            },
          }
        : undefined;
    return {
      promotion,
      current: source.kind === "scratch" ? scratchLabel : source.folder,
      scratch:
        source.kind === "scratch"
          ? undefined
          : option(scratchLabel, { target: { kind: "scratch" } }),
      projects: available
        .filter((item) => different(item.target.folder))
        .map((item) => option(item.label, item)),
      async choose(active) {
        if (consumed || signal !== active) throw Error();
        guard(active);
        const paths = await pickPaths({ folders: true, title: "Choose an already linked folder" });
        guard(active);
        if (!paths.length) return;
        if (paths.length !== 1 || !different(paths[0])) throw Error();
        await checkFolder(active, paths[0]);
        guard(active);
        return option("Linked folder", { target: { kind: "directory", folder: paths[0] } });
      },
      async move(item, active) {
        if (consumed || signal !== active) throw Error();
        const choice = choices.get(item);
        if (!choice) throw Error();
        consumed = true;
        const { target } = choice;
        const latest = await verify(active);
        if (latest.last_seq !== owner.lastSeq || latest.session_version !== owner.sessionVersion)
          throw Error();
        if (target.kind === "project") {
          const fresh = (await projects(active)).find((value) => same(value.target, target));
          if (
            !fresh ||
            fresh.generation !== choice.generation ||
            fresh.revision !== choice.revision ||
            fresh.label !== item.label
          )
            throw Error();
        }
        if (target.kind !== "scratch") await checkFolder(active, target.folder);
        const current = await read();
        guard(active);
        if (current.revision !== expected.revision || !same(source, current.target)) throw Error();
        if (target.kind === "project") {
          const link = linked(target.projectId);
          if (!link || link.folder !== target.folder || link.generation !== choice.generation)
            throw Error();
        }
        const saved = await invoke<Snapshot>("thread_workspace_move", { owner, expected, target });
        guard(active);
        if (!valid(saved) || saved.revision === expected.revision || !same(target, saved.target))
          throw Error();
      },
    };
  };
}
