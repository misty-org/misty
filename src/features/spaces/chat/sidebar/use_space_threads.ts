import { useEffect, useState } from "react";
import { APIRequestError } from "@/api/client/errors";
import { readAPISessionGeneration } from "@/api/client/session";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceEvent, SpaceThread } from "@/features/spaces/api/dto/entities";
import { spaceReadEvent, spacesResyncEvent } from "@/features/spaces/list/spaces_resync";

export function useSpaceThreads(spaceId: string): SpaceThread[] {
  const session = readAPISessionGeneration();
  const [loaded, setLoaded] = useState<{
    session: number;
    spaceId: string;
    threads: SpaceThread[];
  }>();
  useEffect(() => {
    let request = 0;
    let active = true;
    const load = async () => {
      const id = ++request;
      const current = () => active && id === request && session === readAPISessionGeneration();
      try {
        const { threads } = await spacesAPI.threads(spaceId);
        if (current())
          setLoaded({
            spaceId,
            session,
            threads: threads.filter((t) => t.root.space_id === spaceId),
          });
      } catch (error) {
        if (current() && error instanceof APIRequestError && [401, 403, 404].includes(error.status))
          setLoaded(undefined);
      }
    };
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
  }, [spaceId, session]);
  return loaded?.spaceId === spaceId && loaded.session === session ? loaded.threads : [];
}
