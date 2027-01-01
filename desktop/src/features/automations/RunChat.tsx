import { useEffect, useRef, useState } from "react";
import {
  EmptyState,
  MessageComposer,
  MessageComposerSend,
  MessageComposerStop,
  StateMark,
  Text,
} from "@misty-ui/desktop";
import { SaidLine } from "./panel/ChatTab";
import { chatKey, sendToWorkflow, useRunChats } from "./runChatHelpers";
import { RunQuestions } from "./RunSteps";
import { askHost, attempt } from "./workflowHost";

/** Talks to a workflow: each message runs it, and what it ends with is the answer. */
export function RunChat({
  workflow,
  live,
  name,
  before,
}: {
  workflow: string;
  live: boolean;
  name: string;
  /** Something to finish first, such as saving. */
  before?(): Promise<unknown>;
}) {
  const chat = useRunChats((state) => state.chats[chatKey(workflow, live)]);
  const [text, setText] = useState("");
  const end = useRef<HTMLDivElement>(null);
  const said = chat?.said ?? [];
  const run = chat?.run ?? null;
  const busy = Boolean(chat?.sending || run);
  useEffect(() => end.current?.scrollIntoView({ block: "end" }), [said.length, run?.status]);
  const send = () => {
    const message = text.trim();
    if (!message || busy) return;
    setText("");
    void (async () => {
      await before?.();
      await sendToWorkflow(workflow, live, message);
    })();
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="misty-scrollbar-rounded flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-3">
        {said.length ? (
          said.map((each, index) => <SaidLine key={index} said={each} />)
        ) : (
          <EmptyState title={`Write to ${name}`} />
        )}
        <RunQuestions run={run} />
        {busy && !(run?.status === "waiting" && run.asks) ? (
          <span role="status" className="flex items-center gap-2">
            <StateMark kind="working" />
            <Text size="meta" tone="muted">
              Working on it
            </Text>
          </span>
        ) : null}
        <div ref={end} />
      </div>
      <div className="p-3 pt-0">
        <MessageComposer
          variant="card"
          inputProps={{
            "aria-label": "Message",
            placeholder: "Write a message",
            value: text,
            onChange: (event) => setText(event.target.value),
            onKeyDown: (event) => {
              if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
              event.preventDefault();
              send();
            },
          }}
          end={
            run ? (
              <MessageComposerStop
                label="Stop"
                onClick={() => void attempt(() => askHost("cancel", { run: run.id }))}
              />
            ) : (
              <MessageComposerSend label="Send" disabled={!text.trim() || busy} onClick={send} />
            )
          }
        />
      </div>
    </div>
  );
}
