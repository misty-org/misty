import { chooseChatPlace, type MachineSize, type RunPlace } from "@misty/agent-kit/build/machines";
import { expandWorkflowSkillPrompt } from "@misty/agent-kit/composer/workflowSkills";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { diskPathOf } from "@misty/core/project/remoteFolder";
import type { WorktreeSetup } from "@misty/core/workspaces/workspaceRequests";
import { slugifyForWorkspaceName } from "@misty/core/workspaces/workspaceName";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { currentSpaceId } from "@/state/chatStore";
import { keptOnPhone } from "@/state/kept";
import { useStore, type Message } from "@/state/store";
import { newId } from "@/state/turnEvents";
import type { Computer, Workspace } from "@/state/types";
import { askWorkspaces, readTree } from "@/state/workspaceStore";
import { say } from "@/features/settings/notices/passing";
import { findFolder } from "@/features/build/workspaces/projects";

/** Where a new conversation works, and on which branch. */
export type StartPlace = {
  place: RunPlace;
  size?: MachineSize;
  /** What a worktree checks out: a branch that is there, or a new one that starts from `base`. */
  existing?: string;
  /** Left empty, a new branch is named after the message. */
  branch: string;
  base?: string;
};

/** What was made for a conversation that didn't start yet. A second try goes on with it instead of making another. */
type Prepared = {
  /** The conversation's ID. The computer is told it before the first message. */
  id: string;
  workspaceId: string;
  /** What the worktree was asked to be. */
  what: string;
  branch: string;
  tried?: boolean;
  /** The worktree's own workspace, once it is there. */
  madeIn?: string;
  machine?: boolean;
  at: number;
};
/** After this, someone who starts a conversation means another one. */
const SAME_TRY_MS = 60 * 60_000;
export const usePrepared = create<{ prepared?: Prepared }>()(persist((): { prepared?: Prepared } => ({}), { name: "prepared-start", storage: keptOnPhone() }));

const whatOf = ({ existing, branch, base }: StartPlace) => JSON.stringify(existing ? ["existing", existing] : ["new", branch, base ?? ""]);

/** A name from what was asked, with a few letters of its own so that it isn't there already. */
export function branchFrom(text: string, prefix: string) {
  const words = slugifyForWorkspaceName(text.split("\n", 1)[0] ?? "").slice(0, 32).replace(/[-._]+$/, "");
  return `${prefix}${words || "work"}-${newId().slice(0, 4)}`;
}

/** The workspace of the repository's main folder, which a repository's settings belong to. */
export async function mainWorkspace(computerId: string, workspaceId: string) {
  const { repositories } = await askApp(computerId, "workspaces.list", { space: currentSpaceId() });
  const repository = repositories.find((item) => item.workspace === workspaceId || item.checkouts.some((checkout) => checkout.workspace === workspaceId));
  return repository?.checkouts.find((checkout) => checkout.main)?.workspace ?? repository?.workspace ?? workspaceId;
}

/** The worktree a branch has, such as from an earlier try whose answer never came. */
async function madeBefore(computerId: string, branch: string) {
  const { repositories } = await askApp(computerId, "workspaces.list", { space: currentSpaceId() });
  return repositories.flatMap(({ checkouts }) => checkouts).find((checkout) => checkout.branch === branch && checkout.workspace)?.workspace;
}

/**
 * Gets a conversation's place ready and starts it there. Throws when the place can't be had, and then nothing was
 * sent: Misty never puts the work somewhere else by itself.
 */
export async function startInPlace({
  message,
  workspace,
  computer,
  engine,
  threadId,
  at,
  askSetup,
}: {
  message: Message;
  workspace: Workspace;
  computer?: Computer;
  engine: EngineId;
  threadId?: string;
  at: StartPlace;
  /** Shows what the repository wants to run in the worktree. Answers whether it may. */
  askSetup: (setup: WorktreeSetup) => Promise<boolean>;
}): Promise<string> {
  const { start } = useStore.getState();
  const title = message.text.split("\n", 1)[0] ?? message.text;
  const expand = (branch?: string) => ({
    ...message,
    text: expandWorkflowSkillPrompt(message.text, {
      spaceId: workspace.spaceId || currentSpaceId() || undefined,
      branch: branch || undefined,
    }),
  });
  if (at.place === "folder") return start({ message: expand(), workspaceId: workspace.id, engine, threadId, title });
  if (!computer?.online) throw new Error(`${computer?.name ?? "Its computer"} is asleep or offline, so it can’t get ${at.place === "machine" ? "the chat’s own computer" : "the worktree"} ready. Nothing was sent.`);

  if (message.deviceId && message.deviceId !== computer.id) throw new Error(`This workspace is on ${computer.name}, so only an agent there can work in a worktree of it.`);

  const what = whatOf(at);
  const keep = (next: Prepared) => usePrepared.setState({ prepared: next });
  const before = usePrepared.getState().prepared;
  let ready: Prepared;
  if (before && before.workspaceId === workspace.id && before.what === what && Date.now() - before.at < SAME_TRY_MS) ready = before;
  else {
    let branch = at.existing || at.branch.trim();
    if (!branch) branch = branchFrom(message.text, (await askApp(computer.id, "workspaces.worktree.defaults", { workspace: workspace.id })).prefix);
    ready = { id: newId(), workspaceId: workspace.id, what, branch, at: Date.now() };
    keep(ready);
  }

  if (!ready.madeIn) {
    const madeIn = await madeBefore(computer.id, ready.branch);
    // Before the first try it is somebody else's work, and never taken for this conversation's.
    if (madeIn && !ready.tried) throw new Error(`${ready.branch} has a worktree already. Pick another branch, or start in that worktree.`);
    if (madeIn) {
      await readTree(computer.id);
      keep((ready = { ...ready, madeIn }));
    }
  }
  if (!ready.madeIn) {
    keep((ready = { ...ready, tried: true }));
    const { workspace: made, setup, setupProblem } = await askWorkspaces(computer.id, "workspaces.worktree", {
      workspace: workspace.id,
      branch: ready.branch,
      ...(at.existing ? { existing: true } : at.base ? { base: at.base } : {}),
    });
    keep((ready = { ...ready, madeIn: made.id }));
    if (setupProblem) say({ id: `setup ${made.id}`, tone: "error", message: `The worktree is ready, but its setup failed: ${setupProblem}`, stays: true });
    // The chat's own computer has a setup of its own, and nothing of the chat runs outside it.
    if (setup && at.place !== "machine" && (await askSetup(setup)))
      await askWorkspaces(computer.id, "workspaces.setup", { workspace: made.id, sha256: setup.sha256 }).catch((reason: Error) =>
        say({ id: `setup ${made.id}`, tone: "error", message: `The worktree is ready, but its setup failed: ${reason.message}`, stays: true }),
      );
  }
  const worktree = ready.madeIn ?? workspace.id;

  if (at.place === "machine" || ready.machine) {
    const [folder, checkout] = await Promise.all([mainWorkspace(computer.id, workspace.id).then(findFolder), findFolder(worktree)]);
    await chooseChatPlace({ conversation: ready.id, folder: diskPathOf(folder), checkout: diskPathOf(checkout), place: at.place, ...(at.size ? { size: at.size } : {}) }, computer.id);
    keep((ready = { ...ready, machine: at.place === "machine" }));
  }
  const id = start({ message: { ...expand(ready.branch), deviceId: computer.id }, workspaceId: worktree, engine, id: ready.id, title });
  usePrepared.setState({ prepared: undefined });
  return id;
}
