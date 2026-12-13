import { Plus } from "lucide-react";
import { useState } from "react";
import {
  ComposerDock,
  composerScrollClass,
  EmptyState,
  FramedBar,
  IconButton,
  MessageComposer,
  MessageComposerSend,
  notify,
  Text,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { useUserStore } from "@/features/account/core";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { useSideThread } from "@/features/agents/conversations/view/side_thread";
import { AgentThreadConversation } from "@/features/agents/channel-threads/AgentThreadConversation";
import { createThread } from "@/features/agents/channel-threads/thread_actions";
import { sendThreadMessage } from "@/features/agents/channel-threads/thread_runner";
import { findThreadPlace, threadPlaceOf } from "@/features/agents/channel-threads/thread_store";

function Composer(props: {
  placeholder: string;
  disabled: boolean;
  onSend(text: string): Promise<void>;
}) {
  const [text, setText] = useState("");
  const send = async () => {
    const prompt = text.trim();
    if (!prompt || props.disabled) return;
    setText("");
    await props
      .onSend(prompt)
      .catch((error: unknown) =>
        notify({ message: error instanceof Error ? error.message : String(error), tone: "error" }),
      );
  };
  return (
    <ComposerDock aria-label="Side chat composer">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void send();
        }}
      >
        <MessageComposer
          variant="dock"
          inputProps={{
            "aria-label": "Message",
            value: text,
            placeholder: props.placeholder,
            onChange: (event) => setText(event.target.value),
            onKeyDown: (event) => {
              if (event.nativeEvent.isComposing || event.keyCode === 229) return;
              if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                void send();
              }
            },
          }}
          end={
            <MessageComposerSend
              type="submit"
              label="Send"
              disabled={!text.trim() || props.disabled}
            />
          }
        />
      </form>
    </ComposerDock>
  );
}

async function startSideChat(conversationId: string, agentId: string, ask: string, me: string) {
  const from = findThreadPlace(conversationId);
  if (!from) throw new Error("Open the thread again, then start the side chat.");
  const thread = await createThread(from, {
    title: "Side chat",
    open: false,
    members: me ? [me] : [],
  });
  const place = threadPlaceOf(thread, from);
  useSideThread.getState().show({ kind: "thread", conversationId, threadId: thread.id });
  await sendThreadMessage(place, agentId, ask);
}

export default function SideChatPane(props: { conversationId: string; agent: AgentProfile }) {
  const open = useSideThread((state) => state.open);
  const accountId = useAgentAccountId();
  const me = useUserStore((state) => state.me?.id ?? "");
  const threadId =
    open?.kind === "thread" && open.conversationId === props.conversationId
      ? open.threadId
      : undefined;
  const place = threadId ? findThreadPlace(threadId) : undefined;
  const placeholder = "Ask on the side";
  if (!threadId)
    return (
      <section aria-label="Side chat" className="flex min-h-0 flex-1 flex-col">
        <div className={`flex min-h-0 flex-1 flex-col ${composerScrollClass}`}>
          <EmptyState title={`Ask ${props.agent.name} something on the side`} />
        </div>
        <Composer
          placeholder={placeholder}
          disabled={!props.agent.enabled}
          onSend={(text) => startSideChat(props.conversationId, props.agent.id, text, me)}
        />
      </section>
    );
  if (!place) return <EmptyState title="This side chat is gone" />;
  return (
    <section aria-label="Side chat" className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <Text size="control" tone="bright">
            Side chat
          </Text>
        }
      >
        <IconButton label="New side chat" onClick={() => useSideThread.getState().close()}>
          <Plus />
        </IconButton>
      </FramedBar>
      <AgentThreadConversation
        place={place}
        agent={props.agent}
        title="Side chat"
        accountId={accountId}
        canSend={Boolean(props.agent.enabled)}
        onCreateThread={() => undefined}
        composer={() => (
          <Composer
            placeholder={placeholder}
            disabled={!props.agent.enabled}
            onSend={async (text) => {
              await sendThreadMessage(place, props.agent.id, text);
            }}
          />
        )}
      />
    </section>
  );
}
