import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import type { OfficeMessage } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { OfficePlan } from "./office_people";

/** What the background program says when one agent writes to another. */
interface AgentCommEvent {
  id: string;
  kind: string;
  fromAgentId: string;
  toAgentId?: string;
  conversationId?: string;
}

const carriesWords = new Set(["message", "reply", "host_relay"]);
const mostKept = 20;

/** What agents sent each other while the office is open, between the desks they sit at. */
export function useOfficeMessages({
  workers,
  standsFor,
}: Pick<OfficePlan, "workers" | "standsFor">): readonly OfficeMessage[] {
  const [events, setEvents] = useState<readonly AgentCommEvent[]>([]);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const stop = listen<AgentCommEvent>("misty://agent-comm-event", ({ payload }) => {
      if (!payload.toAgentId || !carriesWords.has(payload.kind)) return;
      setEvents((current) => [...current, payload].slice(-mostKept));
    });
    return () => void stop.then((unlisten) => unlisten()).catch(() => undefined);
  }, []);
  return useMemo(() => {
    const seatOf = (id: string) => {
      const known = [id, `bot:${id}`].find((item) => workers.has(item));
      return known && (standsFor.get(known) ?? known);
    };
    return events.flatMap(({ id, fromAgentId, toAgentId }) => {
      const from = seatOf(fromAgentId);
      const to = seatOf(toAgentId!);
      return from && to && from !== to ? [{ id, from, to }] : [];
    });
  }, [events, standsFor, workers]);
}
