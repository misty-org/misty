import type { SpaceMember } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { spaceTypingScopeKey } from "@/features/spaces/list/realtime_types";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { typingLabel } from "@/shared/lib/typing_label";

const typingTimeoutMs = 1_800;
const typingRefreshMs = 1_000;
const emptyTypingByUser: Record<string, number> = {};

export function useSpaceChatTyping(options: {
  spaceId: string;
  conversationId: string;
  threadId?: string;
  currentUserId?: string;
  members: SpaceMember[];
  agents?: string[];
}) {
  const { spaceId, conversationId, threadId, currentUserId, members, agents } = options;
  const sendScoped = useSpacesStore((state) => state.sendTyping);
  const sendTyping = useCallback(
    (space: string, conversation: string, active: boolean, thread?: string) =>
      thread
        ? sendScoped(space, conversation, active, thread)
        : sendScoped(space, conversation, active),
    [sendScoped],
  );
  const scopeKey = spaceTypingScopeKey(spaceId, conversationId, threadId);
  const typingByUser = useSpacesStore(
    (state) => state.typingByConversation[scopeKey] ?? emptyTypingByUser,
  );
  const [now, setNow] = useState(Date.now());
  const active = useRef(false);
  const lastSentAt = useRef(0);
  const stopTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const stop = useCallback(() => {
    if (stopTimer.current) clearTimeout(stopTimer.current);
    stopTimer.current = null;
    if (!active.current) return;
    active.current = false;
    sendTyping(spaceId, conversationId, false, threadId);
  }, [conversationId, sendTyping, spaceId, threadId]);

  const onTextInput = useCallback(
    (text: string) => {
      if (!text.trim()) {
        stop();
        return;
      }
      const timestamp = Date.now();
      if (!active.current || timestamp - lastSentAt.current >= typingRefreshMs) {
        active.current = true;
        lastSentAt.current = timestamp;
        sendTyping(spaceId, conversationId, true, threadId);
      }
      if (stopTimer.current) clearTimeout(stopTimer.current);
      stopTimer.current = setTimeout(stop, typingTimeoutMs);
    },
    [conversationId, sendTyping, spaceId, stop, threadId],
  );

  useEffect(() => stop, [stop]);

  useEffect(() => {
    const expiries = Object.values(typingByUser).filter((expiresAt) => expiresAt > Date.now());
    if (expiries.length === 0) return;
    const timer = setTimeout(() => setNow(Date.now()), Math.min(...expiries) - Date.now() + 10);
    return () => clearTimeout(timer);
  }, [typingByUser]);

  const names = useMemo(
    () =>
      Object.entries(typingByUser)
        .filter(([userId, expiresAt]) => userId !== currentUserId && expiresAt > now)
        .map(([userId]) => members.find((member) => member.user_id === userId))
        .filter((member): member is NonNullable<typeof member> => Boolean(member))
        .map((member) => ({ userId: member.user_id, name: member.name })),
    [currentUserId, members, now, typingByUser],
  );
  const label = useMemo(
    () => typingLabel([...(agents ?? []), ...names.map((person) => person.name)]),
    [agents, names],
  );

  return { label, names, onTextInput, stop };
}
