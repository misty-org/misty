// Notices which files the person's own agents change, on this computer or in a project on another
// one, so the edits can be reviewed. Only what a run says it did counts. Everything else that
// changes a file, from typing to git, passes by here to be kept out of the review.
import type { AiInvocationEvent } from "../runs/invocationTypes";
import { engineOutputOf } from "../turns/runItems";
import type { Item } from "../turns/turnItemTypes";
import { commandChanges, editedPaths, pathInFolder } from "./agentEditItems";
import {
  agentChanged,
  fileSeen,
  getAgentReview,
  otherChanged,
  useAgentReviewStore,
  type AgentReview,
  type AgentRun,
} from "./agentReviewStore";
import { normalizedText, type FileText } from "@misty/core/project/fileText";
import type { ProjectRunFiles, ProjectRunStep } from "@misty/core/project/projectRuns";
import { diskPathOf } from "@misty/core/project/remoteFolder";
import { mergeTextThreeWay } from "@misty/core/project/threeWayMerge";

/** How long a change on disk may wait for the run that made it to say so. */
const CLAIM_MS = 3000;
const MOST_SAVES = 200;
/** How long after a step the same news may still arrive from the file's own watcher. */
const ECHO_MS = 500;

/** What files were before a run, with its folder's address in place of where that is. */
export interface RunFiles extends Omit<ProjectRunFiles, "inside" | "age"> {
  /** The same folder as its own computer writes it. */
  path: string;
  /** When the run began, by this device's clock and never too late. */
  began: number;
}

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
interface OpenFile {
  refresh(): Promise<unknown>;
  /** What the editor shows now. */
  text(): string | null | undefined;
}

/** What an app has open and can read. */
interface AgentEditsPort {
  /** What files were before a run, from the computer it is on. `null` without a copy of them. */
  versions(run: AgentRun, paths: string[], ended: boolean): Promise<RunFiles | null>;
  /** What is in a file now, or nothing when that can't be told. */
  read(folder: string, relative: string): Promise<FileText | undefined>;
  /** The address of a file in a folder. */
  absolute(folder: string, relative: string): string;
  /** What isn't saved yet of a file. */
  draftAt(path: string): { original: string; text: string; serialized?: string } | undefined;
  /** Goes on from the text on disk with the unsaved edits combined with it. */
  takeMerged(path: string, raw: string, merged: string): boolean;
}

export function createAgentEdits(port: AgentEditsPort) {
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
  /** Ends once the reviews from before a reload are back. */
  let recalled: Promise<unknown> = Promise.resolve();

  const versions = (run: AgentRun, paths: string[], ended = false) =>
    port.versions(run, paths, ended).catch(() => null);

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
              absolute: diskPathOf(path),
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
  function diskChanged(path: string, before: string, after: string) {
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
  function reviewOpenFile(path: string) {
    if (waiting.has(path) || writing.has(path)) return;
    for (const file of open.get(path) ?? []) {
      const text = file.text();
      if (text !== undefined && text !== null) fileSeen(path, text);
      return;
    }
  }

  function registerOpenFile(path: string, file: OpenFile) {
    const files = open.get(path) ?? new Set();
    files.add(file);
    open.set(path, files);
    return () => {
      files.delete(file);
      if (!files.size && open.get(path) === files) open.delete(path);
    };
  }

  const underWay = (item: Item) => /^(pending|running|waiting)$/.test(item.status);

  /**
   * What a file was before a run changed it, for an edit that nobody saw happen. Nothing is said when
   * the person's own edits could pass for the agent's.
   */
  async function textBefore(run: Run, path: string, relative: string, began: number) {
    const review = getAgentReview(path);
    if (review) return review.text;
    const save = saves.get(path);
    if (save && save.at >= began) return save.text;
    // Not every save since the run began is known here.
    if (began < savesSince) return undefined;
    const file = (await versions(run.ref, [relative]))?.files[0];
    if (file?.state === "text") return normalizedText(file.text ?? "");
    return file?.state === "absent" ? null : undefined;
  }

  /** Puts one file an agent changed up for review. */
  async function claim(run: Run, relative: string, start?: Promise<FileText | undefined>) {
    const { folder, began } = (await run.folder) ?? {};
    if (!folder || began === undefined) return;
    const path = port.absolute(folder, relative);
    const again = run.claimed.has(relative);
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
        if (typeof shown === "string" && (await port.read(folder, relative))?.text === null) {
          agentChanged(path, shown, null, { run: run.ref });
          return;
        }
        // It already showed the edit, or an old copy that happens to be the same.
        const unseen = () => file!.text() === shown && !getAgentReview(path) && !port.draftAt(path);
        if (again || typeof shown !== "string" || !unseen()) return;
        const before = await textBefore(run, path, relative, began);
        if (before === undefined || before === shown || !unseen()) return;
        agentChanged(path, before, shown, { run: run.ref });
        return;
      }
      const [first, now] = [await start, await port.read(folder, relative)];
      if (!now) return;
      let before = first?.text;
      if (first === undefined || first.text === now.text) {
        // The edit was already on disk when the run said it would start.
        before = await textBefore(run, path, relative, began);
      }
      if (before === undefined || before === now.text) return;
      const draft = port.draftAt(path);
      if (draft && before !== null && now.text !== null && draft.serialized === undefined) {
        const merged = mergeTextThreeWay(normalizedText(draft.original), draft.text, now.text);
        // Overlapping edits open the comparison instead, where the person decides about both.
        if (merged.kind === "conflict") return;
        const raw = now.crlf ? now.text.replace(/\n/g, "\r\n") : now.text;
        const typed = draft.text;
        fileSeen(path, typed);
        if (port.takeMerged(path, raw, merged.merged))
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
    pathInFolder(folder.path, path) ?? pathInFolder(diskPathOf(folder.folder), path);

  /** A command of the agent's ended. Files somebody looks at show at once what it did to them. */
  async function commandEnded(run: Run, command: string) {
    const folder = (await run.folder)?.folder;
    if (!folder) return;
    const known = new Set([...open.keys(), ...useAgentReviewStore.getState().reviews.keys()]);
    for (const path of known) {
      const relative = pathInFolder(folder, path);
      if (!relative) continue;
      const absolute = diskPathOf(path).replaceAll("\\", "/");
      if (!commandChanges(command, { absolute, relative, gone: true })) continue;
      const gone = (await port.read(folder, relative))?.text === null;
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
      const now = await port.read(folder, relative);
      const file = { absolute, relative, gone: now?.text === null };
      if ([...run.commands.values()].some((command) => commandChanges(command, file)))
        await claim(run, relative);
    }
  }

  function runEvent(runId: string, event: AiInvocationEvent) {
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
              paths.add(port.absolute(folder, relative));
              run.expecting.set(item.id, paths);
            }
            return port.read(folder, relative);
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

  /** Takes in the steps of runs in a project on another computer. */
  function stepsElsewhere(root: string, steps: readonly ProjectRunStep[]) {
    for (const { runId, item } of steps) {
      const ref = { runId, root };
      if (item) runStep(ref, item as unknown as Item);
      else runEnded(ref);
    }
  }

  /** Some steps can't be told anymore, so the runs under way there can't be followed further. */
  function stepsMissed(root: string) {
    for (const [key, run] of runs) if (run.ref.root === root) runs.delete(key);
  }

  /** The person saved a file, which is their own edit when a run is asked about it later. */
  function personSaved(path: string, text: string) {
    saves.delete(path);
    saves.set(path, { at: Date.now(), text });
    if (saves.size <= MOST_SAVES) return;
    const [oldest, { at }] = saves.entries().next().value!;
    saves.delete(oldest);
    savesSince = at + 1;
  }

  /** Begins to hear every save of the person's. Runs from before may hold edits of theirs. */
  function startHearing(earlier: Promise<unknown> = Promise.resolve()) {
    savesSince = Date.now();
    recalled = earlier;
  }

  function forget() {
    runs.clear();
    saves.clear();
    savesSince = Infinity;
  }

  /** Rereads files nobody has open, since git or another app may have changed them. */
  async function refreshReviews(folder: string, reviews: ReadonlyMap<string, AgentReview>) {
    for (const { relative, review } of reviewsIn(reviews, folder)) {
      const { path } = review;
      if (open.has(path) || writing.has(path) || port.draftAt(path) || expected(path)) continue;
      const now = await port.read(folder, relative);
      if (getAgentReview(path) === review && now && !writing.has(path)) fileSeen(path, now.text);
    }
  }

  /** A change on disk that nobody claimed yet counts as nobody's agent. */
  function decide(path: string) {
    settle(path);
    reviewOpenFile(path);
  }

  const refreshOpen = async (path: string) => {
    for (const file of open.get(path) ?? []) await file.refresh();
  };

  return {
    runEvent,
    stepsElsewhere,
    stepsMissed,
    diskChanged,
    reviewOpenFile,
    registerOpenFile,
    refreshReviews,
    refreshOpen,
    decide,
    personSaved,
    startHearing,
    forget,
  };
}

/** The files in a workspace that wait for review, by their path in it. */
export function reviewsIn(reviews: ReadonlyMap<string, AgentReview>, folder: string) {
  return [...reviews.values()]
    .flatMap((review) => {
      const relative = pathInFolder(folder, review.path);
      return relative ? [{ relative, review }] : [];
    })
    .sort((a, b) => a.relative.localeCompare(b.relative));
}
