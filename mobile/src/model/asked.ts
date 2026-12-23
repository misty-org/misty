import { askApp, type AppRequestOp, type AppRequests } from "@misty/work/host/app_requests";
import { useCallback, useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { useStore } from "./store";

type Entry = { answer?: unknown; problem?: string; loading: boolean };
type Question = { computerId: string; op: AppRequestOp; args: { workspace?: string } };

/** What computers answered last, so going back to a page shows it at once while it is asked again. */
const useAnswers = create<Record<string, Entry>>(() => ({}));
const onScreen = new Map<string, { question: Question; pages: number }>();
const latest = new Map<string, symbol>();

export const workspaceGone = "This workspace isn’t on any of your computers anymore";

export const reasonOf = (reason: unknown) =>
  reason instanceof Error && reason.message ? reason.message : String(reason || "Something went wrong. Try again.");

async function ask(key: string, { computerId, op, args }: Question) {
  const asked = Symbol();
  latest.set(key, asked);
  const put = (entry: Entry) => {
    if (latest.get(key) === asked) useAnswers.setState((state) => ({ [key]: { ...state[key], ...entry } }));
  };
  put({ loading: true });
  try {
    const answer = await askApp(computerId, op, args as AppRequests[AppRequestOp]["args"]);
    put({ answer, problem: undefined, loading: false });
    return answer;
  } catch (reason) {
    put({ problem: reasonOf(reason), loading: false });
  }
}

/** Asks a computer for something to show, and keeps showing its last answer while it is asked again. */
export function useAsked<Op extends AppRequestOp>(
  computerId: string | undefined,
  op: Op,
  /** Left out while there is nothing to ask yet. */
  args: AppRequests[Op]["args"] | undefined,
) {
  const key = computerId && args ? JSON.stringify([computerId, op, args]) : "";
  const entry = useAnswers((state) => state[key]);
  const question = useMemo(() => {
    if (!key) return undefined;
    const [to, about, given] = JSON.parse(key) as [string, AppRequestOp, Question["args"]];
    return { computerId: to, op: about, args: given };
  }, [key]);
  const reload = useCallback(() => (question ? ask(key, question) : Promise.resolve()), [key, question]);
  useEffect(() => {
    if (!question) return;
    const shown = onScreen.get(key) ?? { question, pages: 0 };
    shown.pages += 1;
    onScreen.set(key, shown);
    if (!useAnswers.getState()[key]?.loading) void ask(key, question);
    return () => {
      shown.pages -= 1;
      if (!shown.pages) onScreen.delete(key);
    };
  }, [key, question]);
  return {
    answer: entry?.answer as AppRequests[Op]["answer"] | undefined,
    problem: entry?.problem,
    loading: !entry || entry.loading,
    reload,
  };
}

/** Asks a computer again after something changed there, for every page that shows the answer. */
export const askAgain = <Op extends AppRequestOp>(computerId: string, op: Op, args: AppRequests[Op]["args"]) =>
  ask(JSON.stringify([computerId, op, args]), { computerId, op, args: args as Question["args"] }) as Promise<AppRequests[Op]["answer"] | undefined>;

/** Something changed in a workspace: what is on screen about it is asked again, and the rest is forgotten. */
export function workspaceChanged(workspace: string) {
  useAnswers.setState(
    (state) =>
      Object.fromEntries(
        Object.entries(state).filter(([key]) => {
          const [, , args] = JSON.parse(key) as [string, string, Question["args"]];
          return args.workspace !== workspace || onScreen.has(key);
        }),
      ),
    true,
  );
  for (const [key, { question }] of onScreen) if (question.args.workspace === workspace) void ask(key, question);
}

type Asks = { [Op in AppRequestOp]: AppRequests[Op]["args"] extends { workspace: string } ? Op : never }[AppRequestOp];

/** Does something in a workspace on its computer, then shows what that changed. */
export async function askWorkspace<Op extends Asks>(workspace: string, op: Op, args: Omit<AppRequests[Op]["args"], "workspace">) {
  const computerId = useStore.getState().workspaces.find((item) => item.id === workspace)?.computerId;
  if (!computerId) throw new Error(`${workspaceGone}.`);
  try {
    return await askApp(computerId, op, { ...args, workspace } as AppRequests[Op]["args"]);
  } finally {
    // Some of it can have happened before it failed.
    workspaceChanged(workspace);
  }
}

/** Runs what a button does, one thing at a time, and holds why the last one failed. */
export function useDoing() {
  const [doing, setDoing] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const run = useCallback(async (name: string, work: () => Promise<unknown>) => {
    setDoing(name);
    setProblem(undefined);
    try {
      await work();
      return true;
    } catch (reason) {
      setProblem(reasonOf(reason));
      return false;
    } finally {
      setDoing(undefined);
    }
  }, []);
  return { doing, problem, setProblem, run };
}
