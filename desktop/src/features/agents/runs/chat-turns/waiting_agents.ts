import { useEffect, useState } from "react";
import { chatTurns } from "./chat_turns";

/** How many agents this chat started still work. The chat goes on when they end. */
export function useWaitingAgents(sessionId: string): number {
  const [waiting, setWaiting] = useState(0);
  useEffect(() => {
    setWaiting(0);
    if (!sessionId || !chatTurns.available()) return;
    let latest = 0;
    const read = () => {
      const asked = ++latest;
      void chatTurns
        .agents(sessionId)
        .then((agents) => {
          if (asked === latest) setWaiting(agents.length);
        })
        // It is asked again when the background program is back.
        .catch(() => undefined);
    };
    const stop = chatTurns.follow((notice) => {
      if (notice.type === "chat_agents" && notice.session_id === sessionId) read();
    }, read);
    read();
    return () => {
      latest = -1;
      stop();
    };
  }, [sessionId]);
  return waiting;
}

export const waitingAgentsLabel = (count: number) =>
  count === 1 ? "Waiting for 1 agent" : `Waiting for ${count} agents`;
