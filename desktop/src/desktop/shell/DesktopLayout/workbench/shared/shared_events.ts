import { useEffect, useRef } from "react";
import {
  onRealtimeOpen,
  spaceSharedWorkspaceEvent,
  spacesResyncEvent,
  type SpaceEvent,
} from "@/features/spaces";

/** What the server says changed. Without ids, anything may have. */
export interface SharedChange {
  workspaceId?: string;
  chatId?: string;
  turnId?: string;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);

/** Hears every change of a Space's shared workspaces, and once more after the connection was away. */
export function useSharedChanges(
  spaceId: string | undefined,
  onChange: (change: SharedChange) => void,
) {
  const latest = useRef(onChange);
  useEffect(() => {
    latest.current = onChange;
  });
  useEffect(() => {
    if (!spaceId) return;
    const hear = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.space_id !== spaceId) return;
      latest.current({
        workspaceId: text(event.payload.workspace_id),
        chatId: text(event.payload.chat_id),
        turnId: text(event.payload.turn_id),
      });
    };
    const everything = () => latest.current({});
    window.addEventListener(spaceSharedWorkspaceEvent, hear);
    window.addEventListener(spacesResyncEvent, everything);
    const stop = onRealtimeOpen(everything);
    return () => {
      window.removeEventListener(spaceSharedWorkspaceEvent, hear);
      window.removeEventListener(spacesResyncEvent, everything);
      stop();
    };
  }, [spaceId]);
}
