import { askApp } from "@misty/work/host/app_requests";
import {
  normalizeCatalog,
  putInSpace,
  type LocalWorkspaceEntry,
} from "@misty/work/workspaces/workspace_list";
import type { WorkspaceRequests, WorkspaceTree } from "@misty/work/workspaces/workspace_requests";
import { checkoutTitle } from "@misty/work/workspaces/worktree_names";
import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { askAgain, useAsked } from "./asked";
import { currentSpaceId, useChats } from "./chat_store";
import { reasonOf } from "./reason";
import { server, ServerError } from "./server";
import { useStore } from "./store";
import type { Computer, Conversation, Workspace } from "./types";

type WorkSyncResponse = {
  revision?: number;
  workspaces: unknown;
};

type WorkspaceList = {
  /** Every synced workspace record from `/me/work-sync`, including un-spaced and archived ones. */
  items: LocalWorkspaceEntry[];
  /** Last synced `/me/work-sync` revision for optimistic concurrency. */
  revision: number;
  /** The Space of every workspace, also of the ones that left the list, for what was worked on in them. */
  spaces: Record<string, string>;
  /** The list was read from the server. */
  loaded?: boolean;
  problem?: string;
  /** Reads what the server knows of every computer's workspaces, awake or not. */
  load: () => Promise<void>;
  /** Moves workspaces to chosen Spaces and syncs the updated catalog to `/me/work-sync`. */
  moveToSpaces: (spaceOf: ReadonlyMap<string, string>) => Promise<void>;
};

function applyCatalogSnapshot(items: LocalWorkspaceEntry[], revision: number) {
  useStore.setState({
    // One that no computer has claimed yet can't be worked in from here. Of the ones put away, only those kept from a Space the person left are shown.
    workspaces: items.flatMap(({ id, name, deviceId, archived, spaceId, leftSpace }) =>
      deviceId && (!archived || leftSpace) ? [{ id, name, computerId: deviceId, spaceId, leftSpace }] : [],
    ),
  });
  return {
    items,
    revision,
    loaded: true,
    spaces: Object.fromEntries(items.flatMap(({ id, spaceId }) => (spaceId ? [[id, spaceId]] : []))),
  };
}

async function fetchWorkSyncSnapshot(): Promise<{ items: LocalWorkspaceEntry[]; revision: number }> {
  const res = await server<WorkSyncResponse>("/me/work-sync");
  const items = normalizeCatalog({ items: res?.workspaces })?.items ?? [];
  const revision = typeof res?.revision === "number" && res.revision >= 0 ? res.revision : 0;
  return { items, revision };
}

function withMovedSpaces(
  items: readonly LocalWorkspaceEntry[],
  spaceOf: ReadonlyMap<string, string>,
  at: number,
): LocalWorkspaceEntry[] {
  const seen = new Set<string>();
  const updated = items.map((item) => {
    const target = spaceOf.get(item.id);
    if (!target) return item;
    seen.add(item.id);
    return { ...item, ...putInSpace(target, at) };
  });
  // Include workspaces learned from an online computer that haven't pushed to work-sync yet.
  for (const [id, target] of spaceOf) {
    if (seen.has(id)) continue;
    const known = useStore.getState().workspaces.find((item) => item.id === id);
    if (!known) continue;
    updated.push({
      id: known.id,
      name: known.name,
      status: "todo",
      deviceId: known.computerId,
      ...putInSpace(target, at),
    });
  }
  return updated;
}

export const useWorkspaceList = create<WorkspaceList>((set, get) => ({
  items: [],
  revision: 0,
  spaces: {},
  load: async () => {
    set({ problem: undefined });
    try {
      const { items, revision } = await fetchWorkSyncSnapshot();
      set(applyCatalogSnapshot(items, revision));
    } catch (reason) {
      set({ problem: reasonOf(reason) });
    }
  },
  moveToSpaces: async (spaceOf) => {
    if (!spaceOf.size) return;
    const at = Date.now();
    let { items, revision, loaded } = get();
    if (!loaded || [...spaceOf.keys()].some((id) => !items.some((item) => item.id === id))) {
      const fresh = await fetchWorkSyncSnapshot();
      items = fresh.items;
      revision = fresh.revision;
    }

    const push = async (base: readonly LocalWorkspaceEntry[], expectedRevision: number) => {
      const next = withMovedSpaces(base, spaceOf, at);
      const saved = await server<WorkSyncResponse>("/me/work-sync", {
        method: "PUT",
        body: JSON.stringify({ expected_revision: expectedRevision, workspaces: next }),
      });
      const savedItems = normalizeCatalog({ items: saved?.workspaces })?.items ?? next;
      const savedRevision =
        typeof saved?.revision === "number" && saved.revision >= 0 ? saved.revision : expectedRevision + 1;
      return { items: savedItems, revision: savedRevision };
    };

    let result: { items: LocalWorkspaceEntry[]; revision: number };
    try {
      result = await push(items, revision);
    } catch (reason) {
      const status =
        typeof ServerError === "function" && reason instanceof ServerError
          ? reason.status
          : typeof reason === "object" && reason !== null && "status" in reason
            ? (reason as { status?: unknown }).status
            : undefined;
      if (status === 409) {
        const fresh = await fetchWorkSyncSnapshot();
        result = await push(fresh.items, fresh.revision);
      } else {
        throw reason;
      }
    }

    set({ ...applyCatalogSnapshot(result.items, result.revision), problem: undefined });

    // Inform online computers immediately so their local repository & workspace lists match before next sync pull.
    const onlineComputers = new Set(
      (useStore.getState().computers ?? []).filter((item) => item.online).map((item) => item.id),
    );
    const touchedComputers = new Set<string>();
    await Promise.allSettled(
      [...spaceOf].map(async ([workspaceId, space]) => {
        const deviceId =
          result.items.find((item) => item.id === workspaceId)?.deviceId ??
          useStore.getState().workspaces.find((item) => item.id === workspaceId)?.computerId;
        if (!deviceId || !onlineComputers.has(deviceId)) return;
        touchedComputers.add(deviceId);
        await askApp(deviceId, "workspaces.change", { workspace: workspaceId, change: { space } });
      }),
    );
    for (const deviceId of touchedComputers) void readTree(deviceId);
  },
}));

/** Whether a workspace is worked in here, and not in another Space or kept from one the person left. */
export const isHere = (item: Workspace, spaceId: string) => !item.leftSpace && (!item.spaceId || item.spaceId === spaceId);

/** The open Space's workspaces, on every computer. */
export function useWorkspaces() {
  const workspaces = useStore((state) => state.workspaces);
  const spaceId = useChats((state) => state.spaceId);
  return useMemo(() => workspaces.filter((item) => isHere(item, spaceId)), [spaceId, workspaces]);
}

/** Whether a conversation belongs to the open Space, as its workspace does. One whose workspace nobody can place shows in every Space. */
export function useIsHere() {
  const workspaces = useStore((state) => state.workspaces);
  const spaces = useWorkspaceList((state) => state.spaces);
  const spaceId = useChats((state) => state.spaceId);
  return useMemo(() => {
    const places = new Map(workspaces.map((item) => [item.id, item]));
    return ({ workspace_id: id }: Pick<Conversation, "workspace_id">) => {
      const workspace = places.get(id);
      return workspace ? isHere(workspace, spaceId) : (spaces[id] ?? spaceId) === spaceId;
    };
  }, [spaceId, spaces, workspaces]);
}

/** An awake computer knows its own workspaces best. The server hears of a change a little later. */
export function putTree(computerId: string, spaceId: string, { repositories, others }: Pick<WorkspaceTree, "repositories" | "others">) {
  const there: Omit<Workspace, "computerId">[] = [
    ...repositories.flatMap(({ workspace, name, checkouts }) => [
      ...(workspace ? [{ id: workspace, name }] : []),
      ...checkouts.flatMap((item) =>
        item.workspace && item.workspace !== workspace ? [{ id: item.workspace, name: item.name === item.branch ? checkoutTitle(name, item.branch) : item.name }] : [],
      ),
    ]),
    ...others,
  ];
  useStore.setState(({ workspaces }) => {
    const known = new Set(workspaces.map((item) => item.id));
    const ids = new Set(there.map((item) => item.id));
    return {
      workspaces: [
        ...there.filter((item) => !known.has(item.id)).map(({ id, name }) => ({ id, name, computerId, spaceId })),
        // The answer is about one Space, so it says nothing of what is in the others.
        ...workspaces.filter((item) => item.computerId !== computerId || !isHere(item, spaceId) || ids.has(item.id)),
      ],
    };
  });
}

/** A computer's workspaces in the open Space as its own sidebar shows them, while it is awake. */
export function useWorkspaceTree(computer: Computer | undefined) {
  const computerId = computer?.online ? computer.id : undefined;
  const space = useChats((state) => state.spaceId);
  const asked = useAsked(space ? computerId : undefined, "workspaces.list", { space });
  const { answer } = asked;
  useEffect(() => {
    if (computerId && answer) putTree(computerId, space, answer);
  }, [answer, computerId, space]);
  return { ...asked, answer: computerId ? answer : undefined };
}

/** Reads a computer's workspaces again, such as after a branch was switched. */
export const readTree = async (computerId: string) => {
  const space = currentSpaceId();
  if (!space) return;
  const tree = await askAgain(computerId, "workspaces.list", { space });
  if (tree) putTree(computerId, space, tree);
};

/** Changes something about a computer's workspaces, then shows what that changed. */
export async function askWorkspaces<Op extends keyof WorkspaceRequests>(computerId: string, op: Op, args: WorkspaceRequests[Op]["args"]): Promise<WorkspaceRequests[Op]["answer"]> {
  try {
    const answer = (await askApp(computerId, op, args)) as WorkspaceRequests[Op]["answer"];
    // It is opened right away, before the list was read again.
    if ("workspace" in answer) {
      const { id, name } = answer.workspace;
      const spaceId = currentSpaceId() || undefined;
      useStore.setState(({ workspaces }) => ({ workspaces: [{ id, name, computerId, spaceId }, ...workspaces.filter((item) => item.id !== id)] }));
    }
    return answer;
  } finally {
    // Some of it can have happened before it failed.
    void readTree(computerId);
  }
}

export async function renameWorkspace({ id, computerId }: Workspace, name: string) {
  await askWorkspaces(computerId, "workspaces.change", { workspace: id, change: { name } });
  useStore.setState(({ workspaces }) => ({ workspaces: workspaces.map((item) => (item.id === id ? { ...item, name } : item)) }));
}

/** Brings a workspace into the open Space, such as one kept from a Space the person left. */
export async function bringHere({ id, computerId }: Workspace) {
  const space = currentSpaceId();
  await askWorkspaces(computerId, "workspaces.change", { workspace: id, change: { space } });
  useStore.setState(({ workspaces }) => ({ workspaces: workspaces.map((item) => (item.id === id ? { ...item, spaceId: space, leftSpace: undefined } : item)) }));
}

/** Moves one workspace to another Space, syncing `/me/work-sync` and notifying its computer if awake. */
export async function moveWorkspaceToSpace(workspace: Workspace, spaceId: string) {
  await useWorkspaceList.getState().moveToSpaces(new Map([[workspace.id, spaceId]]));
}
