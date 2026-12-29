import { useEffect, useRef } from "react";
import { subscribeAccountEvents } from "@/api/account_events";
import { useAuth } from "@/features/account";

/** Runs `onNews` with the ID of what changed whenever the server says something about this topic changed. */
export function useBotNews(topic: "bot_group" | "bot_exchange", onNews: (id: string) => unknown) {
  const userId = useAuth().user?.id;
  const latest = useRef(onNews);
  useEffect(() => {
    latest.current = onNews;
  });
  useEffect(() => {
    if (!userId) return;
    return subscribeAccountEvents(userId, (event) => {
      if (event.topic === topic) latest.current(event.id ?? "");
      else if (event.topic === "reset") latest.current("");
    });
  }, [topic, userId]);
}
