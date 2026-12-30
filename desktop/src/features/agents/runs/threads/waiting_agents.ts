import { useEffect, useMemo, useState } from "react";
import { threads, type ChatAgent } from "./threads";

const emptyAgents: readonly ChatAgent[] = [];
const emptyAgentsByParent: Readonly<Record<string, readonly ChatAgent[]>> = {};

/** Maps a live `ChatAgent` state string to Misty's unified session status. */
export function chatAgentStatus(state: string): "working" | "needs_you" | "idle" {
  switch (state.trim().toLowerCase()) {
    case "waiting":
    case "needs_you":
    case "needs-you":
    case "needs_input":
    case "approval":
    case "blocked":
      return "needs_you";
    case "running":
    case "queued":
    case "working":
    case "starting":
      return "working";
    default:
      return "idle";
  }
}

/** Live agents started by this chat that are still running or waiting. */
export function useChatAgents(sessionId: string): readonly ChatAgent[] {
  const [agents, setAgents] = useState<readonly ChatAgent[]>(emptyAgents);
  useEffect(() => {
    setAgents(emptyAgents);
    if (!sessionId || !threads.available()) return;
    let latest = 0;
    const read = () => {
      const asked = ++latest;
      void threads
        .agents(sessionId)
        .then((rows) => {
          if (asked === latest) setAgents(Array.isArray(rows) ? rows : emptyAgents);
        })
        // It is asked again when the background program is back.
        .catch(() => undefined);
    };
    const stop = threads.follow((news) => {
      if (news.type === "connected" || (news.type === "chat_agents" && news.thread === sessionId))
        read();
    });
    read();
    return () => {
      latest = -1;
      stop();
    };
  }, [sessionId]);
  return agents;
}

/**
 * Watches live child agents started by any of `sessionIds` with one shared host subscription.
 * Returns a map from parent session ID to its currently active child `ChatAgent`s.
 */
export function useChatAgentsByParent(
  sessionIds: readonly string[],
): Readonly<Record<string, readonly ChatAgent[]>> {
  const key = useMemo(() => {
    const unique = Array.from(new Set(sessionIds.map((id) => id.trim()).filter(Boolean))).sort();
    return unique.join("\0");
  }, [sessionIds]);

  const [byParent, setByParent] =
    useState<Readonly<Record<string, readonly ChatAgent[]>>>(emptyAgentsByParent);

  useEffect(() => {
    if (!key || !threads.available()) {
      setByParent(emptyAgentsByParent);
      return;
    }
    const ids = key.split("\0");
    const watched = new Set(ids);
    const generations = new Map<string, number>();
    let disposed = false;

    const readOne = (sessionId: string) => {
      const gen = (generations.get(sessionId) ?? 0) + 1;
      generations.set(sessionId, gen);
      void threads
        .agents(sessionId)
        .then((rows) => {
          if (disposed || generations.get(sessionId) !== gen) return;
          const nextRows = Array.isArray(rows) ? rows : [];
          setByParent((current) => {
            const existing = current[sessionId];
            if (nextRows.length === 0) {
              if (!existing) return current;
              const copy = { ...current };
              delete copy[sessionId];
              return copy;
            }
            if (
              existing &&
              existing.length === nextRows.length &&
              existing.every(
                (item, idx) =>
                  item.id === nextRows[idx]?.id &&
                  item.title === nextRows[idx]?.title &&
                  item.state === nextRows[idx]?.state,
              )
            ) {
              return current;
            }
            return { ...current, [sessionId]: nextRows };
          });
        })
        .catch(() => undefined);
    };

    const readAll = () => {
      for (const id of ids) readOne(id);
    };

    setByParent((current) => {
      const pruned: Record<string, readonly ChatAgent[]> = {};
      let changed = false;
      for (const [parentId, rows] of Object.entries(current)) {
        if (watched.has(parentId)) pruned[parentId] = rows;
        else changed = true;
      }
      return changed ? pruned : current;
    });

    const stop = threads.follow((news) => {
      if (news.type === "connected") readAll();
      else if (news.type === "chat_agents" && watched.has(news.thread)) readOne(news.thread);
    });
    readAll();
    return () => {
      disposed = true;
      stop();
    };
  }, [key]);

  return byParent;
}

/** How many agents this chat started still work. The chat goes on when they end. */
export function useWaitingAgents(sessionId: string): number {
  return useChatAgents(sessionId).length;
}

export const waitingAgentsLabel = (count: number) =>
  count === 1 ? "Waiting for 1 agent" : `Waiting for ${count} agents`;
