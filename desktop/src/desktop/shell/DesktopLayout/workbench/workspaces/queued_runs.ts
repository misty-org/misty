import { Refused } from "@misty/work/host/refused";
import {
  listQueuedMessages,
  queuedMessageTopic,
  type MessageRequest,
  type QueuedMessage,
} from "@misty/work/host/queued_messages";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import { engineRunId } from "@/features/agents";
import {
  chooseMode,
  useCollaborationStore,
  useComposerChoices,
} from "@/features/agents/composer_controls";
import { useSessionRegistry } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { runKey, runPrompt } from "./run_prompt";
import { detailsOf, runnable, sessionOf, working, type Owner } from "./runnable_sessions";
import { loadSavedTurns, settleOpenTurns, trackConversation } from "./session_saving";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";

const lookAgainMs = 30_000;

/** A message whose signature this computer checked. `mode` is never freer than the computer allows. */
interface TakenMessage {
  turn: string;
  mode: string | null;
  args: MessageRequest;
  files: { name: string; mime_type: string; data_url: string }[];
}

const finish = (id: string, refusal?: string) =>
  invoke<void>("host_queued_finish", { id, refusal: refusal ?? null });

/** What the message chose stays chosen in the conversation, as if it was picked in the composer. */
async function choose(account: string, id: string, { args, mode }: TakenMessage) {
  const { model, effort } = args;
  if (model !== undefined || effort !== undefined) {
    await useComposerChoices.getState().load(account, id);
    useComposerChoices.getState().choose(account, id, {
      ...(model !== undefined ? { model } : {}),
      ...(effort !== undefined ? { effort } : {}),
    });
  }
  if (!mode) return;
  await useCollaborationStore.getState().load(id);
  await chooseMode(id, mode);
}

/**
 * Runs a message as if it was typed here. It is finished once its turn has started, or when it can't. Answers
 * "waits" when something typed here went first.
 */
async function run(owner: Owner, message: QueuedMessage): Promise<"waits" | void> {
  const { account } = owner;
  const { id, sessionId } = message;
  const taken = await invoke<TakenMessage | null>("host_queued_take", { id });
  if (!taken) return;
  try {
    if (!taken.args.text?.trim()) throw new Refused("The message is empty.");
    const session = await runnable(owner, sessionId);
    await loadSavedTurns(account, sessionId);
    const runId = await engineRunId(runKey(session.workspaceId, taken.turn));
    // It started before, and Misty closed before it could say so.
    if (sessionOf(sessionId)?.runs.some((turn) => turn.run.id === runId)) return await finish(id);
    trackConversation(account, detailsOf(session));
    await choose(account, sessionId, taken);
    if (working(sessionId)) return "waits";
    await new Promise<void>((started) => {
      void runPrompt(session, taken.args.text, {
        turn: taken.turn,
        files: taken.files.map((file) => ({
          name: file.name,
          mimeType: file.mime_type,
          dataUrl: file.data_url,
        })),
        onStarted: started,
      }).finally(started);
    });
    await finish(id);
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    await finish(id, error.message);
  }
}

/** Runs what the owner's other devices sent to conversations on this computer, one after another in each. */
export function followQueuedMessages(owner: Owner): () => void {
  const { account, deviceId } = owner;
  /** Conversations with a message that waits for the turn before it. */
  let blocked = new Set<string>();
  let stopped = false;
  let reading = false;
  let again = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const read = async () => {
    const messages = (await listQueuedMessages(apiRequest, { computer: deviceId })).filter(
      (message) => message.op === "conversation.message" && message.state !== "refused",
    );
    if (!messages.length) return false;
    // A turn that another window started has to end first too.
    await settleOpenTurns(account);
    let later = false;
    const seen = new Set<string>();
    for (const message of messages) {
      if (stopped) return false;
      const { sessionId } = message;
      if (seen.has(sessionId) || working(sessionId)) {
        blocked.add(sessionId);
        continue;
      }
      seen.add(sessionId);
      try {
        if ((await run(owner, message)) === "waits") blocked.add(sessionId);
      } catch (error) {
        console.warn("A message from another device has to wait.", error);
        later = true;
      }
    }
    return later;
  };

  const update = () => {
    if (stopped || !useSessionRegistry.getState().hydrated) return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    clearTimeout(timer);
    blocked = new Set();
    void read()
      .catch(() => true)
      .then((later) => {
        reading = false;
        if (stopped) return;
        const soon = again || (!later && [...blocked].some((id) => !working(id)));
        again = false;
        if (soon || later) timer = setTimeout(update, soon ? 0 : lookAgainMs);
      });
  };

  const stops = [
    subscribeAccountEvents(account, (event) => {
      if (event.topic === "reset" || event.topic === queuedMessageTopic) update();
    }),
    useWorkspaceStructuredSessionStore.subscribe(() => {
      if (!reading && [...blocked].some((id) => !working(id))) update();
    }),
    useSessionRegistry.subscribe((state, before) => {
      if (state.hydrated && !before.hydrated) update();
    }),
  ];
  window.addEventListener("online", update);
  update();
  return () => {
    stopped = true;
    clearTimeout(timer);
    window.removeEventListener("online", update);
    for (const stop of stops) stop();
  };
}
