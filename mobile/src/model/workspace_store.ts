import { askApp } from "@misty/work/host/app_requests";
import { normalizeCatalog } from "@misty/work/workspaces/workspace_list";
import type { WorkspaceRequests, WorkspaceTree } from "@misty/work/workspaces/workspace_requests";
import { checkoutTitle } from "@misty/work/workspaces/worktree_names";
import { useEffect } from "react";
import { create } from "zustand";
import { askAgain, useAsked } from "./asked";
import { reasonOf } from "./reason";
import { server } from "./server";
import { useStore } from "./store";
import type { Computer, Workspace } from "./types";

type WorkspaceList = {
  /** The list was read from the server. */
  loaded?: boolean;
  problem?: string;
  /** Reads what the server knows of every computer's workspaces, awake or not. */
  load: () => Promise<void>;
};

export const useWorkspaceList = create<WorkspaceList>((set) => ({
  load: async () => {
    set({ problem: undefined });
    try {
      const { workspaces } = await server<{ workspaces: unknown }>("/me/work-sync");
      const items = normalizeCatalog({ items: workspaces })?.items ?? [];
      useStore.setState({
        // One that no computer has claimed yet can't be worked in from here.
        workspaces: items.flatMap(({ id, name, deviceId, archived }) => (deviceId && !archived ? [{ id, name, computerId: deviceId }] : [])),
      });
      set({ loaded: true });
    } catch (reason) {
      set({ problem: reasonOf(reason) });
    }
  },
}));

/** An awake computer knows its own workspaces best. The server hears of a change a little later. */
function putTree(computerId: string, { repositories, others }: WorkspaceTree) {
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
        ...there.filter((item) => !known.has(item.id)).map(({ id, name }) => ({ id, name, computerId })),
        ...workspaces.filter((item) => item.computerId !== computerId || ids.has(item.id)),
      ],
    };
  });
}

/** A computer's workspaces as its own sidebar shows them, while it is awake. */
export function useWorkspaceTree(computer: Computer | undefined) {
  const computerId = computer?.online ? computer.id : undefined;
  const asked = useAsked(computerId, "workspaces.list", {});
  const { answer } = asked;
  useEffect(() => {
    if (computerId && answer) putTree(computerId, answer);
  }, [answer, computerId]);
  return { ...asked, answer: computerId ? answer : undefined };
}

/** Reads a computer's workspaces again, such as after a branch was switched. */
export const readTree = async (computerId: string) => {
  const tree = await askAgain(computerId, "workspaces.list", {});
  if (tree) putTree(computerId, tree);
};

/** Changes something about a computer's workspaces, then shows what that changed. */
export async function askWorkspaces<Op extends keyof WorkspaceRequests>(computerId: string, op: Op, args: WorkspaceRequests[Op]["args"]): Promise<WorkspaceRequests[Op]["answer"]> {
  try {
    const answer = (await askApp(computerId, op, args)) as WorkspaceRequests[Op]["answer"];
    // It is opened right away, before the list was read again.
    if ("workspace" in answer) {
      const { id, name } = answer.workspace;
      useStore.setState(({ workspaces }) => ({ workspaces: [{ id, name, computerId }, ...workspaces.filter((item) => item.id !== id)] }));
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
