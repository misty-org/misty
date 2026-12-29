import { create } from "zustand";
import { errorText } from "@/shared/lib/format";
import {
  onServerWizardEvent,
  type ServerWizardAction,
  type ServerWizardDone,
  type ServerWizardEvent,
  type ServerWizardProblem,
  type ServerWizardStage,
} from "./server_wizard";

export interface ServerActionStage {
  id: ServerWizardStage;
  state: "working" | "done" | "failed";
}

/** An install, update or backup on one server, and what it has said so far. */
export interface ServerActionRun {
  action: ServerWizardAction;
  running: boolean;
  stages: ServerActionStage[];
  lines: string[];
  problems: ServerWizardProblem[];
  /** Set once it finished, however it went. */
  done: ServerWizardDone | null;
}

interface ServerActionStore {
  /** By the server's SSH address. They outlive the page that started them. */
  runs: Record<string, ServerActionRun>;
  start: (
    address: string,
    action: ServerWizardAction,
    work: () => Promise<ServerWizardDone>,
  ) => Promise<ServerWizardDone | null>;
}

const keptLines = 500;

export function afterEvent(run: ServerActionRun, event: ServerWizardEvent): ServerActionRun {
  if (event.action !== run.action || !run.running) return run;
  const state = event.done ? (event.ok ? "done" : "failed") : "working";
  const known = run.stages.some((stage) => stage.id === event.step);
  return {
    ...run,
    stages: known
      ? run.stages.map((stage) => (stage.id === event.step ? { ...stage, state } : stage))
      : [...run.stages, { id: event.step, state }],
    lines: event.line === null ? run.lines : [...run.lines, event.line].slice(-keptLines),
  };
}

let listening: Promise<unknown> | undefined;

export const useServerActionStore = create<ServerActionStore>()((set, get) => {
  const change = (address: string, next: (run: ServerActionRun) => ServerActionRun) =>
    set(({ runs }) => {
      const run = runs[address];
      return run ? { runs: { ...runs, [address]: next(run) } } : {};
    });
  const listen = () =>
    (listening ??= onServerWizardEvent((event) =>
      change(event.address, (run) => afterEvent(run, event)),
    ).catch((error: unknown) => {
      listening = undefined;
      throw error;
    }));
  const finish = (
    address: string,
    done: ServerWizardDone | null,
    problems: ServerWizardProblem[],
  ) =>
    change(address, (run) => ({
      ...run,
      running: false,
      done,
      problems,
      stages: run.stages.map((stage) =>
        stage.state === "working" ? { ...stage, state: done?.ok ? "done" : "failed" } : stage,
      ),
    }));
  return {
    runs: {},
    start: async (address, action, work) => {
      if (get().runs[address]?.running) return null;
      const run = { action, running: true, stages: [], lines: [], problems: [], done: null };
      set(({ runs }) => ({ runs: { ...runs, [address]: run } }));
      try {
        await listen();
        const done = await work();
        finish(address, done, done.problems);
        return done;
      } catch (error) {
        finish(address, null, [{ what: errorText(error), fix: "" }]);
        return null;
      }
    },
  };
});
