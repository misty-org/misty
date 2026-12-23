// Notices which files the person's own agents change on this computer, so the edits can be
// reviewed. Only what a run says it did counts. Everything else that changes a file, from typing
// to git, passes by here to be kept out of the review.
import {
  agentChanged,
  fileSeen,
  finishAgentReview,
  getAgentReview,
  mergeTextThreeWay,
  otherChanged,
  useAgentReviewStore,
  type AgentReview,
} from "@/features/editor";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { invoke } from "@/native/invoke";
import { confirmAction } from "@/shared/lib/confirm_action";
import { engineOutputOf } from "@misty/work/turns/run_items";
import type { Item } from "@misty/work/turns/turn_item_types";
import type { AiInvocationEvent } from "@misty/work/runs/invocation_types";
import { commandChanges, editedPaths, pathInFolder } from "./agent_edit_items";
import { closeCleanSameCheckoutTabs, mutate } from "./file_explorer_writes";
import {
  applyAutoMerge,
  changeOnDisk,
  discardFile,
  documentKey,
  normalizedText,
  onAnyFileSaved,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";
import {
  listWorkspaceDirectory,
  readWorkspaceVersion,
  saveWorkspaceFile,
  workspaceAbsolutePath,
} from "./workspace_files";

/** How long a change on disk may wait for the run that made it to say so. */
const CLAIM_MS = 3000;
/** How long after a step the same news may still arrive from the file's own watcher. */
const ECHO_MS = 500;

type FileText = string | null;
interface Before {
  path: string;
  state: "text" | "absent" | "unknown";
  text?: string;
}
interface RunFiles {
  folder: string;
  files: Before[];
  changed: string[];
}
interface Read {
  text: FileText;
  crlf: boolean;
}
interface Run {
  folder: Promise<string | undefined>;
  root?: string;
  steps: Map<string, Map<string, Promise<Read | undefined>>>;
  finished: Set<string>;
  commands: Map<string, string>;
  /** Commands that are running, and the files that steps under way are about to write. */
  running: Set<string>;
  expecting: Map<string, Set<string>>;
  claimed: Set<string>;
  started: number;
  work: Promise<unknown>;
}

/** An open file. It reads the disk itself, together with what isn't saved yet. */
export interface OpenFile {
  refresh(): Promise<unknown>;
  /** What the editor shows now. */
  text(): FileText | undefined;
}

const runs = new Map<string, Run>();
const open = new Map<string, Set<OpenFile>>();
/** Files an agent is writing, or has just written. */
const writing = new Map<string, number>();
const waiting = new Map<
  string,
  { before: FileText; after: FileText; timer: ReturnType<typeof setTimeout> }
>();
const saves = new Map<string, { at: number; text: string }>();

const versions = (runId: string, paths: string[], ended: boolean) =>
  invoke<RunFiles | null>("agent_run_file_versions", { runId, paths, ended }).catch(() => null);

/** The file's text, `null` when it is gone, or nothing when it isn't text to show. */
async function read(folder: string, relative: string): Promise<Read | undefined> {
  const owner = { account: agentAccountId(), root: folder };
  try {
    const file = await readWorkspaceVersion(owner, relative);
    if (file.kind !== "text" || file.text === null || file.truncated) return undefined;
    return { text: normalizedText(file.text), crlf: file.text.includes("\r\n") };
  } catch {
    // Being unable to read a file isn't the same as the file being gone.
    const parts = relative.split("/");
    for (const [index, name] of parts.entries()) {
      const entries = await listWorkspaceDirectory(owner, parts.slice(0, index).join("/")).catch(
        () => undefined,
      );
      if (!entries) return undefined;
      if (!entries.some((entry) => entry.name === name)) return { text: null, crlf: false };
    }
    return undefined;
  }
}

/** Whether a step that is still under way was written to change this file. */
const expected = (path: string) =>
  [...runs.values()].some(
    (run) =>
      [...run.expecting.values()].some((paths) => paths.has(path)) ||
      [...run.running].some((id) => {
        const relative = run.root && pathInFolder(run.root, path);
        return (
          !!relative &&
          commandChanges(run.commands.get(id) ?? "", { absolute: path, relative, gone: false })
        );
      }),
  );

function settle(path: string, agent: boolean) {
  const change = waiting.get(path);
  if (!change) return false;
  clearTimeout(change.timer);
  waiting.delete(path);
  (agent ? agentChanged : otherChanged)(path, change.before, change.after);
  return true;
}

function expire(path: string) {
  const change = waiting.get(path);
  if (!change) return;
  if (expected(path)) {
    change.timer = setTimeout(() => expire(path), CLAIM_MS);
    return;
  }
  settle(path, false);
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
  if (writing.has(path)) settle(path, true);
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

const draftAt = (path: string) =>
  [...useWorkspaceDrafts.getState().drafts.values()].find(
    (draft) => workspaceAbsolutePath(draft.owner, draft.relative) === path,
  );

/** Puts one file an agent changed up for review. */
async function claim(runId: string, run: Run, relative: string, start?: Promise<Read | undefined>) {
  const folder = await run.folder;
  if (!folder) return;
  const path = workspaceAbsolutePath({ account: agentAccountId(), root: folder }, relative);
  run.claimed.add(relative);
  writing.set(path, (writing.get(path) ?? 0) + 1);
  try {
    if (settle(path, true)) return;
    const files = open.get(path);
    if (files?.size) {
      // It takes the change in itself, which comes back through `diskChanged`.
      const [file] = files;
      const shown = file!.text();
      for (const each of files) await each.refresh();
      if (typeof shown === "string" && (await read(folder, relative))?.text === null)
        agentChanged(path, shown, null);
      return;
    }
    const [first, now] = [await start, await read(folder, relative)];
    if (!now) return;
    let before = first?.text;
    if (first === undefined || first.text === now.text) {
      // The edit was already on disk when the run said it would start.
      const review = getAgentReview(path);
      const save = saves.get(path);
      const known =
        review || (save && save.at >= run.started)
          ? undefined
          : await versions(runId, [relative], false);
      const file = known?.files[0];
      if (review) before = review.text;
      else if (save && save.at >= run.started) before = save.text;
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
        agentChanged(path, typed, normalizedText(merged.merged), now.crlf);
      return;
    }
    fileSeen(path, before);
    agentChanged(path, before, now.text, now.crlf || !!first?.crlf);
  } finally {
    // The file's own watcher may still be on its way with the same news.
    setTimeout(() => {
      const count = (writing.get(path) ?? 1) - 1;
      if (count > 0) writing.set(path, count);
      else writing.delete(path);
      reviewOpenFile(path);
    }, ECHO_MS);
  }
}

function runOf(runId: string): Run {
  let run = runs.get(runId);
  if (!run) {
    run = {
      // Windows may spell the folder in its long form.
      folder: versions(runId, [], false).then((files) => files?.folder.replace(/^\\\\\?\\/, "")),
      steps: new Map(),
      finished: new Set(),
      commands: new Map(),
      running: new Set(),
      expecting: new Map(),
      claimed: new Set(),
      started: Date.now(),
      work: Promise.resolve(),
    };
    const started = run;
    void run.folder.then((folder) => (started.root = folder));
    runs.set(runId, run);
  }
  return run;
}

/** A command of the agent's ended. Files somebody looks at show at once what it did to them. */
async function commandEnded(runId: string, run: Run, command: string) {
  const folder = await run.folder;
  if (!folder) return;
  const known = new Set([...open.keys(), ...useAgentReviewStore.getState().reviews.keys()]);
  for (const path of known) {
    const relative = pathInFolder(folder, path);
    if (!relative) continue;
    const absolute = path.replaceAll("\\", "/");
    if (!commandChanges(command, { absolute, relative, gone: true })) continue;
    const gone = (await read(folder, relative))?.text === null;
    if (gone || commandChanges(command, { absolute, relative, gone }))
      await claim(runId, run, relative);
  }
}

/** Files change through commands too, which only the comparison at the end of a run shows. */
async function endRun(runId: string, run: Run) {
  const folder = await run.folder;
  if (!folder || !run.commands.size) return;
  const ended = await versions(runId, [], true);
  const left = (ended?.changed ?? []).filter((relative) => !run.claimed.has(relative));
  for (const relative of left) {
    const absolute = `${folder.replaceAll("\\", "/")}/${relative}`;
    const now = await read(folder, relative);
    const file = { absolute, relative, gone: now?.text === null };
    if ([...run.commands.values()].some((command) => commandChanges(command, file)))
      await claim(runId, run, relative);
  }
}

export function runEvent(runId: string, event: AiInvocationEvent) {
  if (/^invocation\.(completed|failed|canceled)$/.test(event.type)) {
    const run = runs.get(runId);
    if (!run) return;
    run.work = run.work
      .then(() => endRun(runId, run))
      .catch(() => undefined)
      .finally(() => {
        runs.delete(runId);
        if (!runs.size) saves.clear();
      });
    return;
  }
  const output = engineOutputOf(event);
  if (output?.type !== "item_upserted") return;
  const item = output.data;
  if (item.type === "command") {
    const run = runOf(runId);
    if (run.finished.has(item.id)) return;
    run.commands.set(item.id, item.command);
    if (underWay(item)) {
      run.running.add(item.id);
      return;
    }
    run.finished.add(item.id);
    run.work = run.work
      .then(() => commandEnded(runId, run, item.command))
      .catch(() => undefined)
      .finally(() => run.running.delete(item.id));
    return;
  }
  const paths = editedPaths(item);
  if (!paths.length) return;
  const run = runOf(runId);
  if (run.finished.has(item.id)) return;
  const starts = run.steps.get(item.id) ?? new Map<string, Promise<Read | undefined>>();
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
        run.folder.then((folder) => {
          const relative = folder && pathInFolder(folder, path);
          if (!relative) return undefined;
          if (!run.finished.has(item.id)) {
            const paths = run.expecting.get(item.id) ?? new Set();
            paths.add(workspaceAbsolutePath({ account: agentAccountId(), root: folder }, relative));
            run.expecting.set(item.id, paths);
          }
          return read(folder, relative);
        }),
      );
    if (!done) continue;
    // One at a time, in the order the agent made them.
    run.work = run.work
      .then(async () => {
        const folder = await run.folder;
        const relative = folder && pathInFolder(folder, path);
        if (relative) await claim(runId, run, relative, starts.get(path));
      })
      .catch(() => undefined)
      .finally(() => run.expecting.delete(item.id));
  }
}

export function watchAgentEdits() {
  const stops = [
    watchAllRunEvents(runEvent),
    onAnyFileSaved((path, text) => {
      if (runs.size) saves.set(path, { at: Date.now(), text });
    }),
  ];
  return () => stops.forEach((stop) => stop());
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
    const now = await read(owner.root, relative);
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
  settle(path, false);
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
