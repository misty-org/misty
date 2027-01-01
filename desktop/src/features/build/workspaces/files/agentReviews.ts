// Which files the person's own agents changed, here or in a project open from another computer, and
// what Keep and Undo do with them. The rules are in the shared `agent_edits`.
import { createAgentEdits, reviewsIn } from "@misty/agent-kit/edits/agentEdits";
import { reviewDecidedElsewhere, shareDecisions } from "@misty/agent-kit/edits/agentReviewStore";
import { hostOf, parseRemoteFolder } from "@misty/core/project/remoteFolder";
import {
  finishAgentReview,
  getAgentReview,
  useAgentReviewStore,
  type AgentReview,
} from "@misty/agent-kit/edits/agentReviewStore";
import { onHostBack } from "@features/agents/remote-projects";
import {
  agentAccountId,
  onAgentAccountChange,
  watchAllRunEvents,
} from "@features/agents/runEvents";
import { confirmAction } from "@shared/lib/confirmAction";
import { keepReviews, recallReviews } from "./agentReviewMemory";
import { closeCleanSameCheckoutTabs, mutate } from "./fileExplorerWrites";
import { runFileVersions } from "./runFileVersions";
import { followRunsIn } from "./runsElsewhere";
import {
  applyAutoMerge,
  changeOnDisk,
  discardFile,
  documentKey,
  draftAt,
  onAnyFileSaved,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspaceDrafts";
import {
  listWorkspaceDirectory,
  readFileText,
  saveWorkspaceFile,
  workspaceAbsolutePath,
} from "./workspaceFilesHelpers";

const windows =
  typeof BroadcastChannel === "undefined" ? undefined : new BroadcastChannel("misty-agent-review");
windows?.addEventListener("message", ({ data }: MessageEvent<unknown>) => {
  if (typeof data === "string") reviewDecidedElsewhere(data);
});
shareDecisions((path) => windows?.postMessage(path));

const ownerOf = (root: string) => ({ account: agentAccountId(), root });

const edits = createAgentEdits({
  versions: runFileVersions,
  read: (folder, relative) => readFileText(ownerOf(folder), relative),
  absolute: (folder, relative) => workspaceAbsolutePath(ownerOf(folder), relative),
  draftAt,
  takeMerged(path, raw, merged) {
    const draft = draftAt(path);
    return !!draft && applyAutoMerge(draft.owner, draft.relative, raw, merged);
  },
});
export const { diskChanged, registerOpenFile, reviewOpenFile, runEvent } = edits;

/** Projects on other computers whose runs are followed. */
const elsewhere = new Map<string, AbortController>();

/** Brings back what waited for review before a reload. */
async function recall(root?: string) {
  const account = agentAccountId();
  if (!account) return;
  for (const path of await recallReviews(account, root)) edits.reviewOpenFile(path);
}

/** Watches what agents do in a project on another computer for as long as this window is open. */
export function watchRunsElsewhere(root: string) {
  if (!parseRemoteFolder(root) || elsewhere.has(root)) return;
  const stop = new AbortController();
  elsewhere.set(root, stop);
  const listener = {
    heard: (steps: Parameters<typeof edits.stepsElsewhere>[1]) => edits.stepsElsewhere(root, steps),
    missed: () => edits.stepsMissed(root),
  };
  void recall(root)
    .catch(() => undefined)
    .then(() => followRunsIn(root, listener, stop.signal))
    .finally(() => {
      if (elsewhere.get(root) === stop) elsewhere.delete(root);
    });
}

export function watchAgentEdits() {
  let account = "";
  const signedIn = () => {
    const next = agentAccountId();
    if (!next || next === account) return;
    // They come back when their own account does.
    if (account) useAgentReviewStore.setState({ reviews: new Map() });
    account = next;
    edits.startHearing(recall().catch(() => undefined));
  };
  edits.startHearing();
  signedIn();
  const stops = [
    watchAllRunEvents(runEvent),
    keepReviews(agentAccountId),
    onAgentAccountChange(signedIn),
    // Reviews on a computer that was away can come back now.
    onHostBack((hostId) => {
      for (const root of elsewhere.keys())
        if (hostOf(root) === hostId) void recall(root).catch(() => undefined);
    }),
    onAnyFileSaved(edits.personSaved),
  ];
  return () => {
    stops.forEach((stop) => stop());
    elsewhere.forEach((stop) => stop.abort());
    elsewhere.clear();
    edits.forget();
  };
}

const inWorkspace = (reviews: ReadonlyMap<string, AgentReview>, owner: EditorOwner) =>
  reviewsIn(reviews, owner.root);
export { inWorkspace as reviewsIn };

export const refreshReviews = (owner: EditorOwner, reviews: ReadonlyMap<string, AgentReview>) =>
  edits.refreshReviews(owner.root, reviews);

export const keepAgentEdits = (owner: EditorOwner, relative: string) =>
  finishAgentReview(workspaceAbsolutePath(owner, relative));

async function bringBack(owner: EditorOwner, relative: string, text: string) {
  const parents = relative.split("/").slice(0, -1);
  for (const [index, name] of parents.entries()) {
    const parent = parents.slice(0, index).join("/");
    const there = await listWorkspaceDirectory(owner, parent);
    if (!there.some((entry) => entry.name === name))
      await mutate(owner, {
        action: "createFolder",
        relative: [...parents.slice(0, index), name].join("/"),
      });
  }
  await mutate(owner, { action: "createFile", relative });
  await saveWorkspaceFile(owner, relative, "", text);
}

async function trashNewFile(owner: EditorOwner, relative: string) {
  const parts = relative.split("/");
  const name = parts.pop();
  const entry = (await listWorkspaceDirectory(owner, parts.join("/"))).find(
    (it) => it.name === name,
  );
  if (!entry) return true;
  if (!entry.mutationRevision) throw new Error("Couldn’t move this file to the Trash.");
  if (useWorkspaceDrafts.getState().drafts.has(documentKey(owner, relative))) {
    const sure = await confirmAction(
      `${name} has edits you haven’t saved. Undoing it moves the file to the Trash and drops them.`,
      "Undo the new file?",
    );
    if (!sure || !discardFile(owner, relative)) return false;
  }
  await mutate(owner, { action: "trash", relative, expected: entry.mutationRevision });
  closeCleanSameCheckoutTabs(owner, relative);
  return true;
}

/** Takes an agent's edits out of a file. Kept edits, and everything typed since, stay. */
export async function undoAgentEdits(owner: EditorOwner, relative: string) {
  const path = workspaceAbsolutePath(owner, relative);
  edits.decide(path);
  const review = getAgentReview(path);
  if (!review) return;
  const { base, text, crlf } = review;
  if (base === null) {
    if (!(await trashNewFile(owner, relative))) return;
  } else if (text === null) {
    await bringBack(owner, relative, crlf ? base.replace(/\n/g, "\r\n") : base);
    finishAgentReview(path);
    await edits.refreshOpen(path);
  } else await changeOnDisk(owner, relative, text, base);
  finishAgentReview(path);
}
