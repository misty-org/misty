import { useEffect, useRef } from "react";
import { CirclePause } from "lucide-react";
import { Button, ComposerStatusRow } from "@misty-ui/desktop";
import type { BuildThread } from "@features/build/buildThreads";
import { useChatFacts } from "./chatFacts";
import { openChatLimit } from "./openChatLimit";

/**
 * Says over the message box that the chat is at its limit. `onGoOn` is called once when the limit was raised, with what
 * it said while the chat was paused, so what waited in this window can go on. The chat's computer sees to its own.
 */
export function ChatLimitBar({
  thread,
  onGoOn,
}: {
  thread: BuildThread;
  onGoOn(why: string): void;
}) {
  const paused = useChatFacts((state) => state.work[thread.id]?.paused ?? null);
  const before = useRef(paused);
  const goOn = useRef(onGoOn);
  useEffect(() => {
    goOn.current = onGoOn;
  }, [onGoOn]);
  useEffect(() => {
    const why = before.current;
    before.current = paused;
    if (why && !paused) goOn.current(why);
  }, [paused]);

  if (!paused) return null;
  return (
    <ComposerStatusRow
      icon={CirclePause}
      label="Paused"
      actions={
        <Button size="sm" variant="quiet" onClick={() => openChatLimit(thread)}>
          Change limit
        </Button>
      }
    >
      {paused}
    </ComposerStatusRow>
  );
}
