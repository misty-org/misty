import { listen } from "@tauri-apps/api/event";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

/** One piece of work an agent does in a thread, as this computer's queue knows it. */
export interface ThreadTicket {
  /** Also the ID of the turn it makes. */
  id: string;
  account: string;
  thread: string;
  engine: string;
  folder: string;
  state:
    | "waiting"
    | "checking"
    | "sending"
    | "running"
    | "needs_you"
    | "done"
    | "failed"
    | "stopped"
    | "unknown";
  /** Why it waits or how it failed, in words for the person. */
  why: string;
  held: string;
  position: number;
  startedBy: string;
  createdAt: number;
  startedAt: number | null;
  writtenBy: { human: string; agent?: { engine: string; name: string; thread: string } };
  work: {
    shown: string;
    files?: { name: string; mime: string; size: number }[];
    byItself?: boolean;
  };
  /** The settings it was sent with, as the window gave them. */
  settings?: unknown;
}

/** An agent a chat started that still works. */
export interface ChatAgent {
  id: string;
  title: string;
  state: string;
}

export type ThreadNews =
  | { type: "ticket"; ticket: ThreadTicket }
  /** Everything of a thread that isn't over. */
  | { type: "queue"; thread: string; tickets: ThreadTicket[] }
  | { type: "removed"; ticket: string; thread: string }
  /** Something that went on in the background of a turn that is over ended too. */
  | { type: "step_ended"; ticket: string; thread: string }
  /** The host is there again, and anything may have happened meanwhile. */
  | { type: "connected" }
  /** A turn that began without this app can be followed now. */
  | { type: "shown"; ticket: string }
  | { type: "chat_agents"; thread: string }
  | { type: "wake_ended"; thread: string; message: string };

const ask = <T>(about: Record<string, unknown>) => invoke<T>("threads_ask", { about });

/** The threads of this computer, which its host keeps and runs. */
export const threads = {
  available: hasTauriInternals,
  /** Everything that isn't over. The account is empty while the host doesn't know who is signed in. */
  open: () => ask<{ account: string; tickets: ThreadTicket[] }>({ ask: "open" }),
  /** Answers false when the message doesn't wait anymore. */
  change: (id: string, text: string) => ask<boolean>({ ask: "change", id, text }),
  remove: (id: string) => ask<boolean>({ ask: "remove", id }),
  order: (thread: string, ids: readonly string[]) => ask<null>({ ask: "order", thread, ids }),
  hold: (thread: string, held: boolean) => ask<null>({ ask: "hold", thread, held }),
  /** Gives a message that waits to the turn that runs now. False when its agent can't take it. */
  steerWith: (id: string, run: string) => ask<boolean>({ ask: "steer_with", id, run }),
  /** Gives a thread the settings it has now, for what goes on in it by itself. */
  settings: (thread: string, request: Record<string, unknown>) =>
    ask<null>({ ask: "settings", thread, request }),
  agents: (thread: string) => ask<ChatAgent[]>({ ask: "agents", thread }),
  follow(onNews: (news: ThreadNews) => void): () => void {
    if (!hasTauriInternals()) return () => undefined;
    const stop = listen<ThreadNews>("misty://threads", ({ payload }) => onNews(payload)).catch(
      () => () => undefined,
    );
    return () => void stop.then((unlisten) => unlisten());
  },
};
