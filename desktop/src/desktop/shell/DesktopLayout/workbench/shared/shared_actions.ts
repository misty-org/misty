import { create } from "zustand";
import { notify } from "@misty/ui";
import { spaceCan, type Space } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import type { SharedWorkspace, SharedWorkspacesApi } from "@misty/work/spaces/shared_workspaces";
import { sharedWorkspacesAPI } from "./shared_api";
import { nativeProblem, sharedHere } from "./shared_native";
import { keepSharedWorkspace, refreshSharedWorkspaces } from "./use_shared_workspaces";

/** What can be opened about a shared workspace, each in its own dialog. */
export type SharedAction = "join" | "rename" | "setup" | "leave";

/** The private workspace that someone wants to share. Without one, they pick a project first. */
export interface ProjectToShare {
  workspaceId?: string;
  name?: string;
  folder?: string;
}

/** The dialogs opened from Work's sidebar. */
export const useSharedDialogs = create<{
  share: ProjectToShare | null;
  act: { workspaceId: string; action: SharedAction } | null;
}>(() => ({ share: null, act: null }));

export const shareWorkspace = (project: ProjectToShare = {}) =>
  useSharedDialogs.setState({ share: project });

/** Its creator, and whoever may edit the Space. */
export const mayManage = (
  workspace: SharedWorkspace,
  userId: string,
  space: Space | null | undefined,
) => workspace.created_by === userId || Boolean(space && spaceCan(space, "space.rename"));

type Change = Parameters<SharedWorkspacesApi["change"]>[2];

/** Saves a change right away. With `undo` the notice about it can take it back. */
export async function changeSharedWorkspace(
  workspace: SharedWorkspace,
  change: Change,
  undo?: { message: string; change: Change },
) {
  try {
    keepSharedWorkspace(await sharedWorkspacesAPI.change(workspace.space_id, workspace.id, change));
    if (!undo) return;
    const back = () => void changeSharedWorkspace(workspace, undo.change);
    notify({ message: undo.message, action: { label: "Undo", onSelect: back } });
  } catch (error) {
    notify({ tone: "error", message: errorText(error) });
  }
}

/** Leaves for everyone to see, then lets go of the files here. Work that wasn't sent is never deleted. */
export async function leaveSharedWorkspace(
  account: string,
  workspace: SharedWorkspace,
  deleteFiles: boolean,
) {
  await sharedWorkspacesAPI.leave(workspace.space_id, workspace.id);
  void refreshSharedWorkspaces(workspace.space_id).catch(() => undefined);
  if (!sharedHere.available()) return;
  try {
    const { problem } = await sharedHere.leave(account, workspace.id, deleteFiles);
    if (problem) notify({ message: problem });
  } catch (error) {
    notify({ tone: "error", message: nativeProblem(error).line });
  }
}
