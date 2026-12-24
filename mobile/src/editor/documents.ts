// The files that are open in a project, wherever the app shows them: Work's file page and the Editor have the same
// unsaved edits, and the same edits by agents to look at.
import { useAgentReviewStore, restoreAgentReview, type AgentReview } from "@misty/work/project/agent_review_store";
import { createOpenDocuments, isUnsaved, type KeptDocument } from "@misty/work/project/open_documents";
import { hostOf, serverOf } from "@misty/work/project/remote_folder";
import { followRuns, LONGEST_PAUSE_MS, pause } from "@misty/work/project/run_follower";
import { runFilesElsewhere } from "@misty/work/project/run_files";
import { File } from "expo-file-system";
import { useEffect } from "react";
import { AppState } from "react-native";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { accountFolder, isKeeping } from "@/model/account_folder";
import { keptOnPhone } from "@/model/kept";
import { useStore } from "@/model/store";
import { computerIsBack, computerWith, forgetFolders, projectAt, useWorkspaceFolder } from "./projects";

const fileOf = (name: string) => new File(accountFolder("editor"), `${name}.json`);

function readKept<Kept>(name: string): Kept[] {
  try {
    const file = fileOf(name);
    const kept: unknown = file.exists ? JSON.parse(file.textSync()) : [];
    return Array.isArray(kept) ? (kept as Kept[]) : [];
  } catch (error) {
    console.warn("Unsaved edits couldn't be read.", error);
    return [];
  }
}

function keep(name: string, items: unknown[]) {
  if (!isKeeping()) return;
  const file = fileOf(name);
  if (!items.length) {
    if (file.exists) file.delete();
    return;
  }
  file.parentDirectory.create({ intermediates: true, idempotent: true });
  // Written beside it first, so that a full phone or a crash never leaves half a file.
  const next = fileOf(`${name}.next`);
  next.writeSync(JSON.stringify(items));
  if (file.exists) file.delete();
  next.moveSync(file);
}

export const documents = createOpenDocuments({
  access: projectAt,
  // A run is only looked at in the project it was seen in.
  versions: async ({ runId, root }, paths, ended) => (root ? runFilesElsewhere(projectAt(root), root, runId, paths, ended) : null),
  keep: (unsaved) => keep("unsaved", unsaved),
});
export const { useDocuments } = documents;

documents.restore(readKept<KeptDocument>("unsaved"));
for (const review of readKept<Omit<AgentReview, "changes">>("reviews")) restoreAgentReview(review);
documents.edits.startHearing();

let keeping: ReturnType<typeof setTimeout> | undefined;
const keepReviews = () => {
  clearTimeout(keeping);
  keeping = undefined;
  keep("reviews", [...useAgentReviewStore.getState().reviews.values()]);
};
useAgentReviewStore.subscribe(() => {
  keeping ??= setTimeout(keepReviews, 500);
});

/** Writes down what isn't yet, before Misty may go. */
export function keepEditorNow() {
  documents.keepNow();
  if (keeping) keepReviews();
}
AppState.addEventListener("change", (state) => state !== "active" && keepEditorNow());

// What waited for a computer is saved there once it is back.
useStore.subscribe(({ computers }, before) => {
  if (computers === before.computers) return;
  const were = new Map(before.computers.map(({ id, online }) => [id, online]));
  for (const { id, online } of computers) if (online && !were.get(id)) documents.computerBack(`device:${id}`);
});

const serverAgain = 30_000;
/** Nobody tells the phone that a server is back, so what waits for one is tried again now and then. */
setInterval(() => {
  if (AppState.currentState !== "active") return;
  const { computers } = useStore.getState();
  const waiting = new Set([...useDocuments.getState().documents.values()].flatMap(({ folder, waiting }) => (waiting && serverOf(folder) ? [hostOf(folder)] : [])));
  for (const { id, online } of computers) if (online && waiting.has(`device:${id}`)) documents.computerBack(`device:${id}`);
}, serverAgain);

/** Another person signs in on this phone, or nobody does. */
export function forgetEditor() {
  documents.forget();
  useAgentReviewStore.setState({ reviews: new Map() });
  keepReviews();
  forgetFolders();
  useReached.setState({ reached: {} });
}

const stepped = new Set<(project: string) => void>();

/** Hears that an agent did something in a project that a page shows. */
export const onAgentStep = (hear: (project: string) => void) => void stepped.add(hear);

/** The open files of a project with edits that aren't saved. */
export const unsavedIn = (project: string) => [...useDocuments.getState().documents.values()].filter((document) => document.folder === project && isUnsaved(document));

/** Reads a project's open files again, after something there may have changed them. */
export const refreshOpen = (project: string) => {
  for (const document of useDocuments.getState().documents.values()) if (document.folder === project) void documents.refresh(document.path).catch(() => undefined);
};

type Reached = { reached: Record<string, string> };

/**
 * How far the phone heard what agents did in each project. It goes on from there, so what they did while no page showed
 * the project, or while the phone slept, is still there to look at.
 */
const useReached = create<Reached>()(persist((): Reached => ({ reached: {} }), { name: "agents_heard", storage: keptOnPhone<Reached>() }));

const followed = new Map<string, { pages: number; stop: AbortController }>();

/** Watches what agents do in a project while a page shows something of it. */
export function useAgentsIn(project: string | undefined) {
  useEffect(() => {
    if (!project) return;
    let entry = followed.get(project);
    if (!entry) {
      const stop = new AbortController();
      entry = { pages: 0, stop };
      followed.set(project, entry);
      const back = async (signal: AbortSignal) => {
        const now = new AbortController();
        signal.addEventListener("abort", () => now.abort(), { once: true });
        await Promise.race([computerIsBack(computerWith(project), now.signal), pause(LONGEST_PAUSE_MS, now.signal)]);
        now.abort();
      };
      void followRuns(
        projectAt(project),
        back,
        {
          heard: (steps) => {
            documents.edits.stepsElsewhere(project, steps);
            for (const hear of stepped) hear(project);
          },
          missed: () => {
            documents.edits.stepsMissed(project);
            for (const hear of stepped) hear(project);
          },
          reached: (cursor) => useReached.setState(({ reached }) => ({ reached: { ...reached, [project]: cursor } })),
        },
        stop.signal,
        useReached.getState().reached[project],
      );
    }
    const mine = entry;
    mine.pages += 1;
    return () => {
      mine.pages -= 1;
      if (mine.pages) return;
      mine.stop.abort();
      followed.delete(project);
    };
  }, [project]);
}

/** The same while a page shows a workspace, such as a conversation in it. */
export function AgentsInWorkspace({ id }: { id: string }) {
  useAgentsIn(useWorkspaceFolder(id).folder);
  return null;
}

/** Whether a project's computer can be asked now. */
export const useProjectOnline = (project: string | undefined) =>
  useStore((state) => (project ? state.computers.find((computer) => `device:${computer.id}` === hostOf(project))?.online ?? false : false));

/** Keeps an open file up to date with its computer while it is on the screen. */
export function useFollowFile(path: string | undefined, online: boolean) {
  useEffect(() => {
    if (!path || !online) return;
    const stop = new AbortController();
    void (async () => {
      while (!stop.signal.aborted) {
        const now = documents.get(path);
        if (!now) return;
        try {
          if (!now.revision || now.disk === null) {
            await documents.refresh(path);
            if (!documents.get(path)?.revision) await pause(5000, stop.signal);
            continue;
          }
          const changed = await projectAt(now.folder).waitForChange(now.relative, now.revision);
          if (stop.signal.aborted) return;
          // Its own save changes it as well.
          if (changed && documents.get(path)?.revision === now.revision && !documents.get(path)?.saving) await documents.refresh(path);
          if (changed && documents.get(path)?.overlaps) await pause(5000, stop.signal);
        } catch {
          await pause(5000, stop.signal);
        }
      }
    })();
    const seen = AppState.addEventListener("change", (state) => {
      if (state === "active") void documents.refresh(path).catch(() => undefined);
    });
    return () => {
      stop.abort();
      seen.remove();
    };
  }, [online, path]);
}
