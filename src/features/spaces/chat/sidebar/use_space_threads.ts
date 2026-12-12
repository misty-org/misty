import { useEffect, useState } from "react";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceEvent, SpaceThread } from "@/features/spaces/api/dto/entities";
import { spaceReadEvent, spacesResyncEvent } from "@/features/spaces/list/spaces_resync";

export function useSpaceThreads(spaceId: string): SpaceThread[] {
  const [threads, setThreads] = useState<SpaceThread[]>([]);
  useEffect(() => {
    let active = true;
    const load = () =>
      spacesAPI
        .threads(spaceId)
        .then(({ threads: next }) => {
          if (active) setThreads(next);
        })
        .catch(() => undefined);
    void load();
    const onEvent = () => void load();
    const onRead = (event: Event) => {
      const detail = (event as CustomEvent<{ spaceId?: string; event?: SpaceEvent }>).detail;
      if (detail?.spaceId !== spaceId || !detail.event?.payload.thread_root_id) return;
      void load();
    };
    window.addEventListener("misty:space-message-event", onEvent);
    window.addEventListener(spaceReadEvent, onRead);
    window.addEventListener(spacesResyncEvent, onEvent);
    return () => {
      active = false;
      window.removeEventListener("misty:space-message-event", onEvent);
      window.removeEventListener(spaceReadEvent, onRead);
      window.removeEventListener(spacesResyncEvent, onEvent);
    };
  }, [spaceId]);
  return threads;
}
