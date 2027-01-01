import { useMemo } from "react";
import { Disclosure, Text } from "@misty-ui/desktop";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { wentOn } from "@misty/agent-kit/conversation/wentOn";
import { CollapsibleText } from "./AgentTranscriptParts";

/** The start of a turn that nobody typed: why the chat went on, and what was reported to it. */
export function WentOnMessage({ message }: { message: GlobalAiMessage }) {
  const { why, reports } = useMemo(() => wentOn(message.content), [message.content]);
  const told = reports.filter(({ title, text }) => text || title !== why);
  return (
    <div className="px-4 pt-4" data-slot="went-on" data-message-id={message.id}>
      {told.length ? (
        <Disclosure kind="row" title={why}>
          <div className="flex max-w-[72ch] flex-col gap-3 px-3">
            {told.map(({ id, title, text }) => (
              <div key={id}>
                {title === why ? null : (
                  <Text as="p" size="control" weight="medium" className="m-0">
                    {title}
                  </Text>
                )}
                {text ? (
                  <Text bare as="div" size="control" tone="muted">
                    <CollapsibleText text={text} />
                  </Text>
                ) : null}
              </div>
            ))}
          </div>
        </Disclosure>
      ) : (
        <Text as="p" size="control" tone="muted" className="m-0">
          {why}
        </Text>
      )}
    </div>
  );
}
