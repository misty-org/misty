import { listen } from "@tauri-apps/api/event";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

/** What waits for a chat that goes on by itself. `prompt` is reports, framed as data for its agent. */
export interface WaitingChatTurn {
  turn: string;
  session_id: string;
  prompt: string;
}

/** A turn this computer's background program ran, because no window did. */
export interface OwnChatTurn {
  run_id: string;
  session_id: string;
  engine: string;
  prompt: string;
  folder: string;
  /** Seconds since 1970. */
  started_at: number;
  state: string;
  /** Whether it can be followed by its run now. One that only just started can't yet. */
  ready: boolean;
}

/** An agent a chat started that still works. */
export interface ChatAgent {
  id: string;
  title: string;
  state: string;
}

/** What the background program says about chats that go on by themselves. */
export type ChatTurnNotice =
  | { type: "chat_waiting"; session_id: string }
  | { type: "chat_agents"; session_id: string }
  | { type: "chat_turn"; session_id: string; run_id: string }
  | { type: "wake_ended"; session_id: string; message: string };

/** The chats that go on by themselves, as this computer's background program knows them. */
export const chatTurns = {
  available: hasTauriInternals,
  take: (sessionId: string) => invoke<WaitingChatTurn | null>("host_chat_turn_take", { sessionId }),
  /**
   * Says which run a taken turn is, and answers whether it may start. Without a run, the background program runs the
   * turn itself, as it does when a window takes too long.
   */
  run: (turn: string, runId: string | null) =>
    invoke<boolean>("host_chat_turn_run", { turn, runId }),
  own: () => invoke<OwnChatTurn[]>("host_chat_turns_own"),
  shown: (runIds: readonly string[]) => invoke<void>("host_chat_turns_shown", { runIds }),
  agents: (sessionId: string) => invoke<ChatAgent[]>("host_chat_agents", { sessionId }),
  /** Tells what the background program says, and when it is back after a pause, in which it said nothing. */
  follow(onNotice: (notice: ChatTurnNotice) => void, onBack: () => void): () => void {
    if (!hasTauriInternals()) return () => undefined;
    const stops = [
      listen<ChatTurnNotice>("misty://chat-turns", ({ payload }) => onNotice(payload)),
      listen("misty://host-connected", onBack),
    ].map((stop) => stop.catch(() => () => undefined));
    return () => {
      for (const stop of stops) void stop.then((unlisten) => unlisten());
    };
  },
};
