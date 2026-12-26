import { useEffect } from "react";
import { subscribeAccountEvents } from "@/api/account_events";
import { useAuth } from "@/features/account";
import { useMemory } from "./memory_store";

const waits: Record<string, number> = {
  reset: 300,
  memory: 300,
  memory_file: 300,
  // A running chat says so often. Now only has to be right within a few seconds.
  conversation: 3000,
};

/** Reads memory again when something was learned, corrected or made private, or a chat began or ended. */
export function useMemoryNews() {
  const { user } = useAuth();
  const userId = user?.id ?? "";
  useEffect(() => {
    if (!userId) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let due = Number.POSITIVE_INFINITY;
    const stop = subscribeAccountEvents(userId, (event) => {
      const wait = waits[event.topic];
      if (wait === undefined || Date.now() + wait >= due) return;
      clearTimeout(timer);
      due = Date.now() + wait;
      timer = setTimeout(() => {
        due = Number.POSITIVE_INFINITY;
        void useMemory.getState().load();
      }, wait);
    });
    return () => {
      clearTimeout(timer);
      stop();
    };
  }, [userId]);
}
