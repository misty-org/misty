import { useEffect, useRef, useState, type SetStateAction } from "react";
import { CornerDownRight } from "lucide-react";
import { Button, ComposerDock, ComposerStatusRow } from "@misty-ui/desktop";
import {
  waitingMessages,
  type SharedBuildDoes,
  type SharedBuildTogether,
} from "@misty/work/spaces/sharedBuildWork";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/build-page/workspaces/ThreadComposer";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/useSessionDraft";
import { SharedChatTypingBar } from "./SharedChatTypingBar";
import { SharedBuildQuestions, SharedBuildWaiting } from "./SharedBuildTogether";

/** Writes in someone else's chat. The owner's computer runs it, with the owner's agent. */
export function SharedBuildComposer({
  scope,
  sessionId,
  agentName,
  ownerName,
  userId,
  working,
  known,
  together,
  typed,
  act,
}: {
  scope: string;
  sessionId: string;
  agentName: string;
  ownerName: string;
  userId: string;
  working: boolean;
  known: ReadonlySet<string>;
  together: SharedBuildTogether | undefined;
  typed(draft: string): void;
  act(does: SharedBuildDoes): Promise<boolean>;
}) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [draft, setDraftRaw] = useSessionDraft(scope, "shared-build", sessionId);
  const [sending, setSending] = useState(false);
  const [stopping, setStopping] = useState(false);
  useEffect(() => {
    if (!working) setStopping(false);
  }, [working]);
  const setDraft = (next: SetStateAction<string>) =>
    setDraftRaw((before) => {
      const text = typeof next === "function" ? next(before) : next;
      typed(text);
      return text;
    });

  const send = async (kind: "message" | "steer") => {
    const text = draft.trim();
    if (!text || sending) return;
    setSending(true);
    setDraft("");
    const sent = await act({ kind, text });
    setSending(false);
    if (!sent) setDraftRaw((now) => (now.trim() ? `${text}\n\n${now}` : text));
  };
  const waits = waitingMessages(together, known).length > 0;
  const steers = working && Boolean(draft.trim());

  return (
    <ComposerDock column>
      <SharedBuildQuestions together={together} act={act} />
      <SharedChatTypingBar
        names={together?.people
          .filter((person) => person.typing && person.user_id !== userId)
          .map((person) => person.name)}
      />
      <ThreadComposer
        value={draft}
        setDraft={setDraft}
        textareaRef={textareaRef}
        busy={sending}
        working={working}
        stopping={stopping}
        onStop={() => {
          setStopping(true);
          void act({ kind: "stop" }).then((sent) => sent || setStopping(false));
        }}
        onSubmit={() => void send("message")}
        placeholder={`Message ${agentName} in ${ownerName}’s chat…`}
        status={
          waits || steers ? (
            <>
              <SharedBuildWaiting together={together} known={known} userId={userId} act={act} />
              {steers ? (
                <ComposerStatusRow
                  icon={CornerDownRight}
                  actions={
                    <Button size="sm" variant="quiet" onClick={() => void send("steer")}>
                      Steer now
                    </Button>
                  }
                >
                  {agentName} is working. Sending waits for its turn.
                </ComposerStatusRow>
              ) : null}
            </>
          ) : undefined
        }
      />
    </ComposerDock>
  );
}
