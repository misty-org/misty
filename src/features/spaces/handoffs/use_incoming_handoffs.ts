import { useMemo } from "react";
import { useUserStore } from "@/features/account/core";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useHandledHandoffs } from "./handled_handoffs";
import { incomingHandoffs, pendingHandoffs, type IncomingHandoff } from "./space_posts";

const noMessages: SpaceMessage[] = [];

export function useIncomingHandoffs(spaceId: string): {
  handoffs: IncomingHandoff[] | undefined;
  me: string;
} {
  const me = useUserStore((state) => state.me?.id ?? "");
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const mainChat = useSpacesStore((state) => state.messagesBySpace[spaceId]);
  const handled = useHandledHandoffs(me, spaceId);
  const handoffs = useMemo(() => {
    if (!me || referenceOnly) return [];
    return pendingHandoffs(incomingHandoffs(mainChat ?? noMessages, me), handled);
  }, [handled, mainChat, me, referenceOnly]);
  return { handoffs, me };
}
