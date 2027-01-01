import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { StructuredRunDescriptor } from "@misty/agent-kit/bots/structuredTranscript";
import { threads } from "./threads";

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
  threads.follow((news) => {
    if (news.type !== "wake_ended") return;
    useEndedChats.setState({ [news.thread]: { message: news.message, at: Date.now() } });
  });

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
