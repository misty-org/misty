// Runs an agent in a folder on another computer: one of the person's own, or an SSH server. This computer keeps
// the conversation. That computer runs the agent and no other one takes over, also when it goes away.
import { accountResets } from "@features/account";
import {
  applyTurnOutput,
  type AiInvocationEvent,
  type EngineOutput,
} from "@features/agents/transcript";
import {
  answerIsMissing,
  askHost,
  filesForHost,
  filesProblem,
  type HostFile,
  hostLabel,
  isOfflineError,
  reachHost,
  RemoteProjectError,
  streamFromHost,
  textForHost,
  untilHostBack,
} from "@features/agents/remote-projects";
import type { RemoteFolder } from "@misty/core/project/remoteFolder";
import { turnEvents } from "./turnEvents";

const STOPPED = "Stopped.";
const PAUSE_MS = 2_000;
/** How long a run may stay unknown to its computer after that computer took the message. */
const TRIES_TO_FIND = 4;
const STOP_WAIT_MS = 5_000;

/** Where a conversation's agent works, and what that computer calls the conversation. */
export interface Place {
  folder: RemoteFolder;
  session: string;
}

interface Outcome {
  text: string;
  error?: string;
}

export interface ElsewhereRun extends Place {
  /** Names the run and its request, so sending it again never runs it twice. */
  runId: string;
  engine: string;
  prompt: string;
  /** Optional bounded reference-only transcript carried when moving a chat without server seeding. */
  carriedHistory?: string;
  /** When true, instructs the remote host to reset any stale engine session for this conversation. */
  resetSession?: boolean;
  files?: HostFile[];
  /** The model, effort and mode, asked for once that computer is there. */
  choices(): Promise<{ model?: string; effort?: string; mode?: string }>;
  onEvent(event: AiInvocationEvent): void;
}

interface Live {
  place: Place;
  /** Ends when that computer may no longer be asked to start it. */
  giveUp: AbortController;
  /** Whether that computer took the message. Settles once that is known. */
  taken: Promise<boolean>;
  over: Promise<unknown>;
}

const live = new Map<string, Live>();

/** The computer that works on a run now, when it isn't this one. */
export const placeOfRun = (runId: string): Place | undefined => live.get(runId)?.place;

const AWAY = new Set(["offline", "remote_control_off"]);
const codeOf = (error: unknown) => (error instanceof RemoteProjectError ? error.code : "failed");

/** Another account may not follow what this one started. Its turns stay open until it is back. */
let signedOut = new AbortController();
accountResets.listen(() => {
  signedOut.abort();
  signedOut = new AbortController();
  live.clear();
});

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** Waits for a computer that went away, or a moment for one that was slow. */
async function beforeAskingAgain(hostId: string, error: unknown, signal: AbortSignal) {
  if (!AWAY.has(codeOf(error))) return pause(PAUSE_MS);
  await reachHost(hostId).catch((why: unknown) => {
    if (codeOf(why) === "removed") throw why;
  });
  await untilHostBack(hostId, signal);
}

async function begin(run: ElsewhereRun, signal: AbortSignal): Promise<boolean> {
  const { hostId, path } = run.folder;
  const notSent = (error: unknown) =>
    isOfflineError(error)
      ? new RemoteProjectError(
          "offline",
          `${hostLabel(hostId)} is offline. Your message wasn’t sent.`,
        )
      : error;
  const tooMuch = filesProblem(run.files ?? []);
  if (tooMuch) throw new Error(tooMuch);
  const reached = reachHost(hostId).then(() => run.choices());
  const { model, effort, mode } = await reached.catch((error: unknown) => {
    throw notSent(error);
  });
  // Once it was asked, only that computer knows whether the agent started, so it is asked again.
  let asked = false;
  while (!signal.aborted) {
    try {
      const files = await filesForHost(hostId, run.files ?? []);
      const beside = path + (files.length ? JSON.stringify(files) : "");
      const promptText = run.carriedHistory?.trim()
        ? `${run.carriedHistory.trim()}\n\n${run.prompt}`
        : run.prompt;
      const prompt = await textForHost(hostId, "prompt", promptText, beside);
      if (signal.aborted) return false;
      asked = true;
      await askHost(hostId, "remote.turn.start", {
        project: true,
        session: run.session,
        run_id: run.runId,
        request_id: run.runId,
        provider: run.engine,
        location: path,
        approval_policy: mode ?? "supervised",
        ...(run.resetSession ? { reset_session: true } : {}),
        ...(model ? { model } : {}),
        ...(effort ? { effort } : {}),
        ...(files.length ? { files } : {}),
        ...prompt,
      });
      return true;
    } catch (error) {
      if (!asked) throw notSent(error);
      if (!answerIsMissing(error)) throw error;
      await beforeAskingAgain(hostId, error, signal);
    }
  }
  return false;
}

type Said =
  | { event: "run"; seq: number; output: EngineOutput }
  | { event: "run.over"; state: string };

type Followed = "ended" | "interrupted" | "closed";

/** A computer that keeps failing at this isn't asked forever. */
const MOST_FAILURES = 10;

/** Shows what a run says until its end. A lost connection goes on where it stopped. */
async function follow(
  { folder }: Place,
  runId: string,
  onEvent: (event: AiInvocationEvent) => void,
  options: { taken: boolean; onFound?: () => void },
): Promise<Outcome> {
  const { hostId, path } = folder;
  const events = turnEvents();
  const { signal } = signedOut;
  let last = 0;
  let error: string | undefined;
  let found = false;
  const hear = (said: Said): Followed | undefined => {
    if (said.event === "run.over") return "interrupted";
    const { seq, output } = said;
    const end = output.type === "terminal";
    if (seq <= last && !end) return undefined;
    last = Math.max(last, seq);
    applyTurnOutput(runId, output);
    for (const event of events.of(output)) {
      if (event.type === "invocation.failed") error = event.error;
      if (event.type === "invocation.canceled") error = STOPPED;
      onEvent(event);
    }
    return end ? "ended" : undefined;
  };

  for (let unknown = 0, failures = 0; ;) {
    if (signal.aborted) return new Promise(() => {});
    try {
      let close: (() => void) | undefined;
      const how = await new Promise<Followed>((resolve, reject) => {
        let done = false;
        const finish = (state: Followed) => {
          if (done) return;
          done = true;
          resolve(state);
        };
        const first = () => {
          failures = 0;
          if (!found) options.onFound?.();
          found = true;
        };
        streamFromHost<unknown, Said>(
          hostId,
          "project.subscribe",
          { root: path, run_id: runId, since: last },
          {
            onData: (said) => {
              if (done) return;
              first();
              const state = hear(said);
              if (state) finish(state);
            },
            onClose: () => finish("closed"),
          },
        ).then((stream) => {
          close = stream.close;
          first();
        }, reject);
      });
      // The end can come before the request itself has returned.
      if (how !== "closed") {
        if (!close) await pause(0);
        close?.();
      }
      if (how === "ended") return { text: events.text(), error };
      if (how === "interrupted")
        return {
          text: events.text(),
          error: `The agent on ${hostLabel(hostId)} stopped before it finished.`,
        };
      await pause(PAUSE_MS / 4);
    } catch (cause) {
      const code = codeOf(cause);
      if (code === "no_stream") {
        // The host answers this when it doesn't know the run.
        if (!options.taken || ++unknown >= TRIES_TO_FIND)
          return {
            text: events.text(),
            error: `${hostLabel(hostId)} doesn’t have this message. Send it again.`,
          };
        await pause(PAUSE_MS / 4);
      } else if (AWAY.has(code) || code === "no_answer")
        await beforeAskingAgain(hostId, cause, signal);
      else if (code === "failed" && ++failures < MOST_FAILURES) await pause(PAUSE_MS);
      else throw cause;
    }
  }
}

/** Stops a run whose computer may still start it, once that is known. */
async function stopLater({ place, taken }: Live, runId: string) {
  if (!(await taken)) return;
  const { hostId } = place.folder;
  const { signal } = signedOut;
  while (!signal.aborted) {
    try {
      await askHost(hostId, "turn.stop", { session: place.session, run_id: runId });
      return;
    } catch (error) {
      if (!answerIsMissing(error)) return;
      await beforeAskingAgain(hostId, error, signal).catch(() => undefined);
    }
  }
}

/** Runs a message on the computer its folder is on. */
export async function runElsewhere(run: ElsewhereRun): Promise<Outcome> {
  const { runId } = run;
  const giveUp = new AbortController();
  const stopped = new Promise<"stopped">((resolve) =>
    giveUp.signal.addEventListener("abort", () => resolve("stopped"), { once: true }),
  );
  const starting = begin(run, giveUp.signal);
  const place = { folder: run.folder, session: run.session };
  let end = () => {};
  const entry: Live = {
    place,
    giveUp,
    taken: starting.then(
      // When this gave up without an answer, that computer may have started it all the same.
      (taken) => taken || giveUp.signal.aborted,
      () => false,
    ),
    over: new Promise<void>((resolve) => (end = resolve)),
  };
  live.set(runId, entry);
  try {
    if ((await Promise.race([starting, stopped])) === "stopped") {
      void stopLater(entry, runId);
      return { text: "", error: STOPPED };
    }
    return await follow(place, runId, run.onEvent, { taken: true });
  } finally {
    live.delete(runId);
    end();
  }
}

/** Follows a run that went on while this window was closed. It waits for a computer that is away. */
export async function followElsewhere(
  runId: string,
  place: Place,
  onEvent: (event: AiInvocationEvent) => void,
  onFound: () => void,
): Promise<Outcome> {
  let end = () => {};
  const over = new Promise<void>((resolve) => (end = resolve));
  live.set(runId, { place, giveUp: new AbortController(), taken: Promise.resolve(true), over });
  try {
    return await follow(place, runId, onEvent, { taken: false, onFound });
  } finally {
    live.delete(runId);
    end();
  }
}

const reached = async (hostId: string, op: string, args: Record<string, unknown>) => {
  try {
    await askHost(hostId, op, args);
  } catch (error) {
    if (!isOfflineError(error)) throw error;
    throw new RemoteProjectError(
      "offline",
      `${hostLabel(hostId)} is offline. The agent there wasn’t told.`,
    );
  }
};

/** Stops a run. It counts as stopped once that computer says so. */
export async function stopElsewhere(runId: string): Promise<void> {
  const run = live.get(runId);
  if (!run) return;
  const waiting = await Promise.race([run.taken.then(() => false), pause(0).then(() => true)]);
  if (waiting) return run.giveUp.abort();
  const { folder, session } = run.place;
  await reached(folder.hostId, "turn.stop", { session, run_id: runId });
  await Promise.race([run.over, pause(STOP_WAIT_MS)]);
}

/** Tells a working agent something more. The same `messageId` is never said twice. */
export async function steerElsewhere(runId: string, text: string, messageId: string) {
  const run = live.get(runId);
  if (!run) throw new Error("That turn has ended.");
  const { folder, session } = run.place;
  await reached(folder.hostId, "turn.steer", {
    session,
    run_id: runId,
    text,
    client_message_id: messageId,
  });
}

/** Answers what an agent asked. An answer that already arrived counts as given. */
export async function answerElsewhere(runId: string, requestId: string, answer: unknown) {
  const run = live.get(runId);
  if (!run) throw new Error("That turn has ended.");
  const { folder, session } = run.place;
  try {
    await reached(folder.hostId, "remote.turn.answer", {
      session,
      request_id: requestId,
      answer,
    });
  } catch (error) {
    if (!(error instanceof RemoteProjectError) || error.code !== "already_answered") throw error;
  }
}
