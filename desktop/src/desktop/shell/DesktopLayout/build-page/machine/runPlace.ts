import { notify } from "@misty-ui/desktop";
import {
  chooseChatPlace,
  chooseFolderPlace,
  folderPlace,
  removeMachine,
  type MachineSize,
  type RunPlace,
} from "@misty/work/build/machines";
import { diskPathOf } from "@misty/work/project/remoteFolder";
import { useHostsStore } from "@/features/account";
import {
  getBuildThread,
  getBuildThreadsState,
  updateBuildThread,
  type BuildCheckoutMode,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { currentDesktopDeviceId } from "@/desktop/shell/DesktopLayout/build-page/workspaces/elsewhere/deviceHandoff";
import { sizeName } from "./machineWords";
import { machineChatOf, tellFailure, type MachineChat } from "./useMachine";

export const placeName: Record<RunPlace, string> = {
  folder: "This folder",
  worktree: "A worktree",
  machine: "Its own computer",
};

export const placeOf = (mode: BuildCheckoutMode): RunPlace =>
  mode === "machine" ? "machine" : mode === "local" ? "folder" : "worktree";

const modeOf: Record<RunPlace, BuildCheckoutMode> = {
  folder: "local",
  worktree: "worktree",
  machine: "machine",
};

const chatNow = (thread: BuildThread): MachineChat =>
  machineChatOf(thread, currentDesktopDeviceId(), useHostsStore.getState().devices);

const agree = (chat: MachineChat, checkout: string, place: RunPlace, size?: MachineSize) =>
  chooseChatPlace(
    {
      conversation: chat.conversation,
      folder: chat.folder,
      checkout,
      place,
      ...(size ? { size } : {}),
    },
    chat.host,
  );

/** Picks where a chat runs, before its first message. The computer that runs it hears of a machine first. */
export async function chooseRunPlace(
  scope: string,
  thread: BuildThread,
  place: RunPlace,
  size?: MachineSize,
): Promise<void> {
  const chat = chatNow(thread);
  if (place === "machine" && chat.refused) throw new Error(chat.refused);
  if (place === "machine" || thread.worktreeMode === "machine")
    await agree(chat, chat.folder, place, size);
  // The first message went out while the computer answered, and its place is settled.
  if (getBuildThread(scope, thread.id)?.started) return;
  updateBuildThread(
    scope,
    thread.id,
    {
      worktreeMode: modeOf[place],
      checkoutPath: thread.folderPath,
      ...(place === "folder"
        ? { worktreeBranch: undefined, baseBranch: undefined, carryUncommitted: false }
        : {}),
    },
    false,
  );
}

/**
 * The last step before a chat's first message. A chat that should have its own computer isn't sent until the computer
 * that runs it has agreed, so its commands never run in the folder instead.
 */
export async function settleMachinePlace(thread: BuildThread, checkout: string): Promise<void> {
  if (thread.worktreeMode !== "machine") return;
  const chat = chatNow(thread);
  if (chat.refused) throw new Error(chat.refused);
  await agree(chat, diskPathOf(checkout), "machine");
}

/** Throws away the computer of a chat that is being deleted. */
export async function dropMachine(thread: BuildThread): Promise<void> {
  if (thread.worktreeMode !== "machine") return;
  const chat = chatNow(thread);
  if (!chat.refused)
    await removeMachine({ conversation: chat.conversation, sure: true }, chat.host);
}

export type FolderPlace = { place: RunPlace; size: MachineSize };

/** Gives a chat that was just made the place new chats in its folder get. */
export async function takeFolderPlace(
  scope: string,
  created: BuildThread,
  known?: FolderPlace,
): Promise<void> {
  // Someone who asked for a worktree keeps it.
  if (created.started || created.worktreeMode !== "local") return;
  const chat = chatNow(created);
  if (chat.refused) return;
  const chosen = known ?? (await folderPlace(chat.folder, chat.host).catch(() => undefined));
  if (!chosen || chosen.place === "folder") return;
  const now = getBuildThread(scope, created.id);
  if (!now || now.started || now.worktreeMode !== "local") return;
  // It shows its place at once. Sending asks again, so a failure here can't end in the folder.
  updateBuildThread(scope, now.id, { worktreeMode: modeOf[chosen.place] }, false);
  if (chosen.place === "machine")
    await agree(chat, chat.folder, "machine", chosen.size).catch(tellFailure);
}

/** Starts a chat the way `start` does, in the place its folder uses. */
export function startInFolderPlace(
  scope: string,
  known: FolderPlace | undefined,
  start: () => void,
): void {
  const before = getBuildThreadsState(scope).lastThreadId;
  start();
  const id = getBuildThreadsState(scope).lastThreadId;
  const created = id && id !== before ? getBuildThread(scope, id) : undefined;
  if (created) void takeFolderPlace(scope, created, known);
}

const newChatsRun: Record<RunPlace, string> = {
  folder: "New chats here run in this folder",
  worktree: "New chats here get a worktree",
  machine: "New chats here get their own computer",
};

export async function changeFolderPlace(
  folder: string,
  host: string | null,
  before: FolderPlace,
  next: FolderPlace,
  changed: (now: FolderPlace) => void,
): Promise<void> {
  changed(await chooseFolderPlace({ folder, ...next }, host));
  notify({
    message:
      before.place === next.place
        ? `New chats here get a ${sizeName[next.size].toLowerCase()} computer`
        : newChatsRun[next.place],
    action: {
      label: "Undo",
      onSelect: () =>
        void chooseFolderPlace({ folder, ...before }, host)
          .then(changed)
          .catch(tellFailure),
    },
  });
}
