import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { StructuredRunDescriptor } from "@misty/work/bots/structured_transcript";
import { chatTurns } from "./chat_turns";

interface Ended {
  message: string;
  at: number;
}

/** Why a chat doesn't go on by itself any more, until its owner writes in it again. */
export const useEndedChats = create<Record<string, Ended>>()(
  persist((): Record<string, Ended> => ({}), { name: "misty.ended-chats:v1" }),
);

function forget(sessionId: string) {
  const { [sessionId]: gone, ...rest } = useEndedChats.getState();
  if (gone) useEndedChats.setState(rest, true);
}

/** Remembers why chats stopped, also those nobody looks at. */
export const followEndedChats = () =>
  chatTurns.follow(
    (notice) => {
      if (notice.type !== "wake_ended") return;
      const ended = { message: notice.message, at: Date.now() };
      useEndedChats.setState({ [notice.session_id]: ended });
    },
    () => undefined,
  );

/** Why this chat stopped going on by itself. A message its owner sent after that answers it. */
export function useChatEnded(
  sessionId: string,
  runs: readonly { run: StructuredRunDescriptor }[],
): string {
  const ended = useEndedChats((all) => all[sessionId]);
  const answered =
    ended !== undefined &&
    runs.some(({ run }) => !run.by_itself && Date.parse(run.created_at ?? "") > ended.at);
  useEffect(() => {
    if (answered) forget(sessionId);
  }, [answered, sessionId]);
  return ended && !answered ? ended.message : "";
}
