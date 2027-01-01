import {
  backgroundWorkList,
  backgroundWorkStop,
  backgroundWorkStopAll,
  type BackgroundStopKind,
} from "@api/native/backgroundWork";
import {
  codexGoalClear,
  codexGoalGet,
  codexGoalPause,
  codexGoalResume,
  codexGoalSet,
} from "@api/native/codexGoals";
import { readHostProcesses, stopHostProcess } from "@api/native/hostResources";
import { turnUndoApply, turnUndoPreview, turnUndoStatus } from "@api/native/turnUndo";
import { switchSpaceWindow } from "@app/windows";
import {
  agentAccountId,
  stopReadAloud,
  thisComputerDeviceId,
  toggleReadAloud,
} from "@features/agents";
import { forgetVisits, listVisits } from "@features/browser/place/suggestions";
import { sharedWorkspacesAPI } from "@features/build/shared/sharedApi";
import {
  ensureBuildChatUploadedForShare,
  loadBuildChatShareState,
  saveBuildChatShareState,
  stopBuildChatShare,
} from "@features/build/shared/sharedBuildChatStore";
import { useSpacesStore } from "@features/spaces";
import { canShareBuildChat } from "@misty/together/sharedBuildChats";
import type { SharedTurn } from "@misty/together/sharedWorkspaces";
import { threadOf } from "@app/desktop-shell/window-tools/askedChat";
import {
  dateOf,
  needAgreement,
  text,
  type Input,
} from "@app/desktop-shell/window-tools/hub/shared";
import type { Here } from "@app/desktop-shell/window-tools/windowTools";

const MOST_SPOKEN = 5_000;

const spaceOf = (spaceId: string) => {
  const space = useSpacesStore.getState().spaces.find(({ id }) => id === spaceId);
  if (!space) throw new Error("The owner isn't in that Space. spaces_list names them.");
  return space;
};

async function membersOf(spaceId: string) {
  const { membersBySpace, loadMembers } = useSpacesStore.getState();
  if (!membersBySpace[spaceId]) await loadMembers(spaceId);
  return useSpacesStore.getState().membersBySpace[spaceId] ?? [];
}

const shownTurn = (turn: SharedTurn) => ({
  id: turn.id,
  chatId: turn.chat_id,
  senderId: turn.user_id,
  text: turn.text,
  state: turn.state,
  ...(turn.reason ? { reason: turn.reason } : {}),
});

async function sharedWorkspace(input: Input) {
  const space = spaceOf(text(input.spaceId));
  const workspace = await sharedWorkspacesAPI.get(space.id, text(input.workspaceId));
  return { space, workspace };
}

export const chatTools = {
  "app.switch_space": (input: Input, here: Here) => {
    const space = spaceOf(text(input.spaceId));
    if (space.id !== here.spaceId) switchSpaceWindow(space.id);
    return { spaceId: space.id, name: space.name };
  },

  "goals.get": async (input: Input, here: Here) => {
    const { id } = await threadOf(input, here);
    return { threadId: id, goal: await codexGoalGet(id, true) };
  },
  "goals.set": async (input: Input, here: Here) => {
    const thread = await threadOf(input, here);
    if (thread.engine !== "codex")
      throw new Error("Only a Codex chat can have a goal it goes on with by itself.");
    return codexGoalSet(thread.id, text(input.objective), Number(input.tokenBudget) || null);
  },
  "goals.control": async (input: Input, here: Here) => {
    const { id } = await threadOf(input, here);
    const op = text(input.op);
    if (op === "pause") return codexGoalPause(id);
    if (op === "resume") return codexGoalResume(id);
    await codexGoalClear(id);
    return { threadId: id, goal: null };
  },

  "turns.list": async (input: Input, here: Here) => {
    const { id } = await threadOf(input, here);
    const turns = await turnUndoStatus(id);
    return {
      threadId: id,
      turns: turns.map(({ runId, turnNumber, fileCount, revertedAtMs }) => ({
        runId,
        turn: turnNumber,
        files: fileCount,
        undoneAt: dateOf(revertedAtMs),
      })),
    };
  },
  "turns.preview_undo": async (input: Input, here: Here) =>
    turnUndoPreview((await threadOf(input, here)).id, text(input.runId)),
  "turns.undo": async (input: Input, here: Here) =>
    turnUndoApply((await threadOf(input, here)).id, text(input.runId)),

  "background.list": async (input: Input, here: Here) =>
    backgroundWorkList((await threadOf(input, here)).id),
  "background.stop": async (input: Input, here: Here) => {
    const { id } = await threadOf(input, here);
    const workId = text(input.workId);
    if (!workId) return backgroundWorkStopAll(id);
    const kind = text(input.kind) as BackgroundStopKind;
    if (!kind) throw new Error("Say what kind of work it is, as background_list does.");
    await backgroundWorkStop(id, kind, workId);
    return { stopped: workId };
  },

  "processes.list": async () => ({ processes: await readHostProcesses() }),
  "processes.stop": async (input: Input) => {
    const pid = Number(input.pid);
    const found = (await readHostProcesses()).find((process) => process.pid === pid);
    if (!found?.stoppable)
      throw new Error("Misty runs no program with that pid that can be stopped.");
    await stopHostProcess(pid, input.force === true);
    return { stopped: found.name };
  },

  "history.list": async (input: Input) => {
    const visits = await listVisits(text(input.query), undefined, Number(input.limit) || 50);
    return {
      pages: visits.map(({ url, title, lastVisit }) => ({
        url,
        title,
        visitedAt: dateOf(lastVisit),
      })),
    };
  },
  "history.forget": async (input: Input) => {
    const url = text(input.url);
    // Without an address everything would go, which only the owner does.
    if (!url) throw new Error("Say which page with url, as history_list gives it.");
    await forgetVisits(url);
    return { forgotten: url };
  },

  "voice.speak": async (input: Input, here: Here) => {
    const words = text(input.text);
    if (!words || words.length > MOST_SPOKEN)
      throw new Error(`Give a text of at most ${MOST_SPOKEN} characters.`);
    await toggleReadAloud({ messageId: `said:${here.runId}:${Date.now()}`, text: words });
    return { speaking: true };
  },
  "voice.stop": async () => {
    await stopReadAloud();
    return { speaking: false };
  },

  "chats.sharing": async (input: Input, here: Here) => {
    const { id } = await threadOf(input, here);
    const state = await loadBuildChatShareState(id);
    return {
      threadId: id,
      shared: Boolean(state?.shared),
      ...(state?.shared
        ? { spaceId: state.space_id, readers: state.viewers.map(({ user_id }) => user_id) }
        : {}),
    };
  },
  "chats.share": async (input: Input, here: Here) => {
    const thread = await threadOf(input, here);
    const account = agentAccountId();
    if (!account || account === "local")
      throw new Error("The owner has to sign in to share a chat.");
    const shareable = canShareBuildChat({
      id: thread.id,
      workspaceId: thread.id,
      startedBy: thread.startedBy,
      parentThreadId: thread.parentThreadId,
      archived: thread.archived,
    });
    if (!shareable)
      throw new Error("Chats of Bots and helpers, and archived ones, can't be shared.");
    const space = spaceOf(text(input.spaceId));
    const members = await membersOf(space.id);
    const wanted = [...new Set((input.memberIds as string[]).map(String))];
    const readers = wanted.map((id) => {
      const member = members.find(({ user_id }) => user_id === id);
      if (!member) throw new Error(`${id} isn't in ${space.name}. spaces_members_list names them.`);
      return member;
    });
    await needAgreement(
      `${readers.map(({ name }) => name).join(", ")} of ${space.name} will read all of “${thread.title}”, also what comes later.`,
      "Share this chat?",
    );
    await ensureBuildChatUploadedForShare(account, thread, await thisComputerDeviceId());
    const state = await saveBuildChatShareState(thread.id, space.id, wanted);
    return { threadId: thread.id, shared: state.shared, readers: wanted };
  },
  "chats.unshare": async (input: Input, here: Here) => {
    const { id } = await threadOf(input, here);
    await stopBuildChatShare(id);
    return { threadId: id, shared: false };
  },

  "workspaces.queue": async (input: Input) => {
    const { space, workspace } = await sharedWorkspace(input);
    const turns = await sharedWorkspacesAPI.queue(space.id, workspace.id);
    return { workspace: workspace.name, state: workspace.state, turns: turns.map(shownTurn) };
  },
  "workspaces.send": async (input: Input) => {
    const { space, workspace } = await sharedWorkspace(input);
    const words = text(input.text);
    await needAgreement(
      `Everyone in “${workspace.name}” will read it, and it runs on this computer with your agent:\n\n${words}`,
      "Send this message?",
    );
    const turn = await sharedWorkspacesAPI.ask(space.id, workspace.id, {
      id: crypto.randomUUID(),
      chat_id: text(input.chatId),
      text: words,
      engine_id: workspace.engine_id,
    });
    return shownTurn(turn);
  },
  "workspaces.cancel": async (input: Input) => {
    const { space, workspace } = await sharedWorkspace(input);
    const turnId = text(input.turnId);
    const turns = await sharedWorkspacesAPI.queue(space.id, workspace.id);
    const turn = turns.find(({ id }) => id === turnId);
    if (!turn) throw new Error("That message doesn't wait or run anymore.");
    if (turn.user_id !== agentAccountId())
      await needAgreement(
        `It is someone else's message in “${workspace.name}”:\n\n${turn.text}`,
        "Cancel this message?",
      );
    await sharedWorkspacesAPI.cancel(space.id, workspace.id, turnId);
    return { canceled: turnId };
  },
};
