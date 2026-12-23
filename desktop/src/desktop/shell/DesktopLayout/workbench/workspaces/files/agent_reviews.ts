// Notices which files the person's own agents change, here or in a project open from another
// computer, so the edits can be reviewed. Only what a run says it did counts. Everything else that
// changes a file, from typing to git, passes by here to be kept out of the review.
import {
  agentChanged,
  fileSeen,
  finishAgentReview,
  getAgentReview,
  mergeTextThreeWay,
  onHostBack,
  otherChanged,
  useAgentReviewStore,
  type AgentReview,
  type AgentRun,
} from "@/features/editor";
import {
  agentAccountId,
  onAgentAccountChange,
  watchAllRunEvents,
} from "@/features/agents/run_events";
import { confirmAction } from "@/shared/lib/confirm_action";
import { hostOf, parseRemoteFolder, pathOf } from "@/shared/lib/remote_folder";
import { engineOutputOf } from "@misty/work/turns/run_items";
import type { Item } from "@misty/work/turns/turn_item_types";
import type { AiInvocationEvent } from "@misty/work/runs/invocation_types";
import { commandChanges, editedPaths, pathInFolder } from "./agent_edit_items";
import { keepReviews, recallReviews } from "./agent_review_memory";
import { closeCleanSameCheckoutTabs, mutate } from "./file_explorer_writes";
import { runFileVersions } from "./run_file_versions";
import { followRunsIn, type RunListener } from "./runs_elsewhere";
import {
  applyAutoMerge,
  changeOnDisk,
  discardFile,
  documentKey,
  draftAt,
  normalizedText,
  onAnyFileSaved,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";
import {
  listWorkspaceDirectory,
  readFileText,
  saveWorkspaceFile,
  workspaceAbsolutePath,
  type FileText,
} from "./workspace_files";

/** How long a change on disk may wait for the run that made it to say so. */
const CLAIM_MS = 3000;
const MOST_SAVES = 200;
/** How long after a step the same news may still arrive from the file's own watcher. */
const ECHO_MS = 500;

interface Folder {
  folder: string;
  /** The same folder as its own computer writes it. */
  path: string;
  began: number;
}
interface Run {
  ref: AgentRun;
  folder: Promise<Folder | undefined>;
  root?: string;
  steps: Map<string, Map<string, Promise<FileText | undefined>>>;
  finished: Set<string>;
  commands: Map<string, string>;
  /** Commands that are running, and the files that steps under way are about to write. */
  running: Set<string>;
  expecting: Map<string, Set<string>>;
  claimed: Set<string>;
  work: Promise<unknown>;
}

/** An open file. It reads the disk itself, together with what isn't saved yet. */
export interface OpenFile {
  refresh(): Promise<unknown>;
  /** What the editor shows now. */
  text(): string | null | undefined;
}

const runs = new Map<string, Run>();
const open = new Map<string, Set<OpenFile>>();
/** Files an agent is writing, or has just written. */
const writing = new Map<string, { count: number; run: AgentRun }>();
const waiting = new Map<
  string,
  { before: string | null; after: string | null; timer: ReturnType<typeof setTimeout> }
>();
/** What the person saved lately, and since when no such save is missing here. */
const saves = new Map<string, { at: number; text: string }>();
let savesSince = Infinity;
/** Projects on other computers whose runs are followed. */
const elsewhere = new Map<string, AbortController>();
/** Ends once the reviews from before a reload are back. */
let recalled: Promise<unknown> = Promise.resolve();

const ownerOf = (root: string) => ({ account: agentAccountId(), root });

const versions = (run: AgentRun, paths: string[], ended = false) =>
  runFileVersions(run, paths, ended).catch(() => null);

/** Whether a step that is still under way was written to change this file. */
const expected = (path: string) =>
  [...runs.values()].some(
    (run) =>
      [...run.expecting.values()].some((paths) => paths.has(path)) ||
      [...run.running].some((id) => {
        const relative = run.root && pathInFolder(run.root, path);
        return (
          !!relative &&
          commandChanges(run.commands.get(id) ?? "", {
            absolute: pathOf(path),
            relative,
            gone: false,
          })
        );
      }),
  );

function settle(path: string, run?: AgentRun) {
  const change = waiting.get(path);
  if (!change) return false;
  clearTimeout(change.timer);
  waiting.delete(path);
  if (run) agentChanged(path, change.before, change.after, { run });
  else otherChanged(path, change.before, change.after);
  return true;
}

function expire(path: string) {
  const change = waiting.get(path);
  if (!change) return;
  if (expected(path)) {
    change.timer = setTimeout(() => expire(path), CLAIM_MS);
    return;
  }
  settle(path);
  reviewOpenFile(path);
}

/** An open file changed on disk. Whether an agent did that may only turn out in a moment. */
export function diskChanged(path: string, before: string, after: string) {
  if (before === after) return;
  const earlier = waiting.get(path);
  if (earlier) clearTimeout(earlier.timer);
  waiting.set(path, {
    before: earlier ? earlier.before : before,
    after,
    timer: setTimeout(() => expire(path), CLAIM_MS),
  });
  const now = writing.get(path);
  if (now) settle(path, now.run);
}

/** Keeps a review in step with an open file, whichever way its text changed. */
export function reviewOpenFile(path: string) {
  if (waiting.has(path) || writing.has(path)) return;
  for (const file of open.get(path) ?? []) {
    const text = file.text();
    if (text !== undefined && text !== null) fileSeen(path, text);
    return;
  }
}

export function registerOpenFile(path: string, file: OpenFile) {
  const files = open.get(path) ?? new Set();
  files.add(file);
  open.set(path, files);
  return () => {
    files.delete(file);
    if (!files.size && open.get(path) === files) open.delete(path);
  };
}

const underWay = (item: Item) => /^(pending|running|waiting)$/.test(item.status);

/** Puts one file an agent changed up for review. */
async function claim(run: Run, relative: string, start?: Promise<FileText | undefined>) {
  const { folder, began } = (await run.folder) ?? {};
  if (!folder || began === undefined) return;
  const path = workspaceAbsolutePath(ownerOf(folder), relative);
  run.claimed.add(relative);
  writing.set(path, { count: (writing.get(path)?.count ?? 0) + 1, run: run.ref });
  try {
    if (settle(path, run.ref)) return;
    const files = open.get(path);
    if (files?.size) {
      // It takes the change in itself, which comes back through `diskChanged`.
      const [file] = files;
      const shown = file!.text();
      for (const each of files) await each.refresh();
      if (
        typeof shown === "string" &&
        (await readFileText(ownerOf(folder), relative))?.text === null
      )
        agentChanged(path, shown, null, { run: run.ref });
      return;
    }
    const [first, now] = [await start, await readFileText(ownerOf(folder), relative)];
    if (!now) return;
    let before = first?.text;
    if (first === undefined || first.text === now.text) {
      // The edit was already on disk when the run said it would start.
      const review = getAgentReview(path);
      const save = saves.get(path);
      const saved = save && save.at >= began ? save : undefined;
      // Without every save since the run began, the person's own edits could pass for the agent's.
      const file =
        review || saved || began < savesSince
          ? undefined
          : (await versions(run.ref, [relative]))?.files[0];
      if (review) before = review.text;
      else if (saved) before = saved.text;
      else if (file?.state === "text") before = normalizedText(file.text ?? "");
      else if (file?.state === "absent") before = null;
      else return;
    }
    if (before === undefined || before === now.text) return;
    const draft = draftAt(path);
    if (draft && before !== null && now.text !== null && draft.serialized === undefined) {
      const merged = mergeTextThreeWay(normalizedText(draft.original), draft.text, now.text);
      // Overlapping edits open the comparison instead, where the person decides about both.
      if (merged.kind === "conflict") return;
      const raw = now.crlf ? now.text.replace(/\n/g, "\r\n") : now.text;
      const typed = draft.text;
      fileSeen(path, typed);
      if (applyAutoMerge(draft.owner, draft.relative, raw, merged.merged))
        agentChanged(path, typed, normalizedText(merged.merged), {
          crlf: now.crlf,
          run: run.ref,
        });
      return;
    }
    fileSeen(path, before);
    agentChanged(path, before, now.text, { crlf: now.crlf || !!first?.crlf, run: run.ref });
  } finally {
    // The file's own watcher may still be on its way with the same news.
    setTimeout(() => {
      const now = writing.get(path);
      if (now && now.count > 1) writing.set(path, { ...now, count: now.count - 1 });
      else writing.delete(path);
      reviewOpenFile(path);
    }, ECHO_MS);
  }
}

const keyOf = ({ runId, root }: AgentRun) => (root ? `${root}\n${runId}` : runId);

function runOf(ref: AgentRun): Run {
  const key = keyOf(ref);
  let run = runs.get(key);
  if (!run) {
    run = {
      ref,
      folder: versions(ref, []).then((found) => found ?? undefined),
      steps: new Map(),
      finished: new Set(),
      commands: new Map(),
      running: new Set(),
      expecting: new Map(),
      claimed: new Set(),
      // Edits from before a reload come back first, so that a new one is added to them.
      work: recalled,
    };
    const added = run;
    void run.folder.then((found) => (added.root = found?.folder));
    runs.set(key, run);
  }
  return run;
}

/** A path that a step names, inside the run's folder. */
const relativeIn = (folder: Folder, path: string) =>
  pathInFolder(folder.path, path) ?? pathInFolder(pathOf(folder.folder), path);

/** A command of the agent's ended. Files somebody looks at show at once what it did to them. */
async function commandEnded(run: Run, command: string) {
  const folder = (await run.folder)?.folder;
  if (!folder) return;
  const known = new Set([...open.keys(), ...useAgentReviewStore.getState().reviews.keys()]);
  for (const path of known) {
    const relative = pathInFolder(folder, path);
    if (!relative) continue;
    const absolute = pathOf(path).replaceAll("\\", "/");
    if (!commandChanges(command, { absolute, relative, gone: true })) continue;
    const gone = (await readFileText(ownerOf(folder), relative))?.text === null;
    if (gone || commandChanges(command, { absolute, relative, gone })) await claim(run, relative);
  }
}

/** Files change through commands too, which only the comparison at the end of a run shows. */
async function endRun(run: Run) {
  const { folder, path } = (await run.folder) ?? {};
  if (!folder || !path || !run.commands.size) return;
  const ended = await versions(run.ref, [], true);
  const left = (ended?.changed ?? []).filter((relative) => !run.claimed.has(relative));
  for (const relative of left) {
    const absolute = `${path.replaceAll("\\", "/")}/${relative}`;
    const now = await readFileText(ownerOf(folder), relative);
    const file = { absolute, relative, gone: now?.text === null };
    if ([...run.commands.values()].some((command) => commandChanges(command, file)))
      await claim(run, relative);
  }
}

export function runEvent(runId: string, event: AiInvocationEvent) {
  if (/^invocation\.(completed|failed|canceled)$/.test(event.type)) return runEnded({ runId });
  const output = engineOutputOf(event);
  if (output?.type === "item_upserted") runStep({ runId }, output.data);
}

function runEnded(ref: AgentRun) {
  const run = runs.get(keyOf(ref));
  if (!run) return;
  run.work = run.work
    .then(() => endRun(run))
    .catch(() => undefined)
    .finally(() => runs.delete(keyOf(ref)));
}

function runStep(ref: AgentRun, item: Item) {
  if (item.type === "command") {
    const run = runOf(ref);
    if (run.finished.has(item.id)) return;
    run.commands.set(item.id, item.command);
    if (underWay(item)) {
      run.running.add(item.id);
      return;
    }
    run.finished.add(item.id);
    run.work = run.work
      .then(() => commandEnded(run, item.command))
      .catch(() => undefined)
      .finally(() => run.running.delete(item.id));
    return;
  }
  const paths = editedPaths(item);
  if (!paths.length) return;
  const run = runOf(ref);
  if (run.finished.has(item.id)) return;
  const starts = run.steps.get(item.id) ?? new Map<string, Promise<FileText | undefined>>();
  run.steps.set(item.id, starts);
  const done = item.status === "completed";
  if (done) run.finished.add(item.id);
  const under = underWay(item);
  if (!done && !under) {
    run.expecting.delete(item.id);
    return;
  }
  for (const path of paths) {
    if (!done && !starts.has(path))
      starts.set(
        path,
        run.folder.then((found) => {
          const relative = found && relativeIn(found, path);
          if (!relative) return undefined;
          const { folder } = found;
          if (!run.finished.has(item.id)) {
            const paths = run.expecting.get(item.id) ?? new Set();
            paths.add(workspaceAbsolutePath(ownerOf(folder), relative));
            run.expecting.set(item.id, paths);
          }
          return readFileText(ownerOf(folder), relative);
        }),
      );
    if (!done) continue;
    // One at a time, in the order the agent made them.
    run.work = run.work
      .then(async () => {
        const found = await run.folder;
        const relative = found && relativeIn(found, path);
        if (relative) await claim(run, relative, starts.get(path));
      })
      .catch(() => undefined)
      .finally(() => run.expecting.delete(item.id));
  }
}

/** Brings back what waited for review before a reload. */
async function recall(root?: string) {
  const account = agentAccountId();
  if (!account) return;
  for (const path of await recallReviews(account, root)) reviewOpenFile(path);
}

/** Watches what agents do in a project on another computer for as long as this window is open. */
export function watchRunsElsewhere(root: string) {
  if (!parseRemoteFolder(root) || elsewhere.has(root)) return;
  const stop = new AbortController();
  elsewhere.set(root, stop);
  const listener: RunListener = {
    heard(steps) {
      for (const { runId, item } of steps) {
        const ref = { runId, root };
        if (item) runStep(ref, item as unknown as Item);
        else runEnded(ref);
      }
    },
    missed() {
      for (const [key, run] of runs) if (run.ref.root === root) runs.delete(key);
    },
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
    recalled = recall().catch(() => undefined);
  };
  signedIn();
  savesSince = Date.now();
  const stops = [
    watchAllRunEvents(runEvent),
    keepReviews(agentAccountId),
    onAgentAccountChange(signedIn),
    // Reviews on a computer that was away can come back now.
    onHostBack((hostId) => {
      for (const root of elsewhere.keys())
        if (hostOf(root) === hostId) void recall(root).catch(() => undefined);
    }),
    onAnyFileSaved((path, text) => {
      saves.delete(path);
      saves.set(path, { at: Date.now(), text });
      if (saves.size <= MOST_SAVES) return;
      const [oldest, { at }] = saves.entries().next().value!;
      saves.delete(oldest);
      savesSince = at + 1;
    }),
  ];
  return () => {
    stops.forEach((stop) => stop());
    elsewhere.forEach((stop) => stop.abort());
    elsewhere.clear();
    runs.clear();
    saves.clear();
    savesSince = Infinity;
  };
}

/** The files in a workspace that wait for review, by their path in it. */
export function reviewsIn(reviews: ReadonlyMap<string, AgentReview>, owner: EditorOwner) {
  return [...reviews.values()]
    .flatMap((review) => {
      const relative = pathInFolder(owner.root, review.path);
      return relative ? [{ relative, review }] : [];
    })
    .sort((a, b) => a.relative.localeCompare(b.relative));
}

/** Rereads files nobody has open, since git or another app may have changed them. */
export async function refreshReviews(
  owner: EditorOwner,
  reviews: ReadonlyMap<string, AgentReview>,
) {
  for (const { relative, review } of reviewsIn(reviews, owner)) {
    const { path } = review;
    if (open.has(path) || writing.has(path) || draftAt(path) || expected(path)) continue;
    const now = await readFileText(owner, relative);
    if (getAgentReview(path) === review && now && !writing.has(path)) fileSeen(path, now.text);
  }
}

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
  settle(path);
  reviewOpenFile(path);
  const review = getAgentReview(path);
  if (!review) return;
  const { base, text, crlf } = review;
  if (base === null) {
    if (!(await trashNewFile(owner, relative))) return;
  } else if (text === null) {
    await bringBack(owner, relative, crlf ? base.replace(/\n/g, "\r\n") : base);
    finishAgentReview(path);
    for (const file of open.get(path) ?? []) await file.refresh();
  } else await changeOnDisk(owner, relative, text, base);
  finishAgentReview(path);
}
