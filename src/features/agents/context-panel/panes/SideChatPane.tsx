import { ArrowLeft, Plus } from "lucide-react";
import { useContext, useLayoutEffect, useRef } from "react";
import {
  ComposerDock,
  composerSubmissionIntentForKey,
  composerScrollClass,
  EmptyState,
  FramedBar,
  IconButton,
  MessageComposer,
  MessageComposerSend,
  notify,
  Text,
} from "@misty/ui";
import { useChatOptions } from "@/features/settings/chat_options";
import type { AgentProfile } from "@/shared/schemas";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { AgentReplyTarget } from "@/features/agents/conversations/view/AgentComposeNotices";
import { TaskParentContext, useSideThread } from "@/features/agents/conversations/view/side_thread";
import {
  blankSideDraft,
  SideChatAccess,
  sideScope,
  updateSideDraft,
  useSideDrafts,
  type SideChatTarget,
} from "@/features/agents/conversations/view/side_chat_drafts";
import { AgentThreadConversation } from "@/features/agents/channel-threads/AgentThreadConversation";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { panelIdentity } from "./panel_thread";
import { workflowThread } from "./workflow_task";
import { SideThreadActions } from "./SideThreadActions";
import { sendSideChat, sideChatPlace } from "./side_chat_send";

function Composer({
  target,
  agentName,
  threadId,
  branch,
}: {
  target: SideChatTarget;
  agentName: string;
  threadId?: string;
  branch?: boolean;
}) {
  const scope = sideScope(target, threadId);
  const { sendShortcut } = useChatOptions();
  const draft = useSideDrafts((state) => state.drafts[scope] ?? blankSideDraft);
  const field = useRef<HTMLTextAreaElement>(null);
  const current = useRef("");
  const disabled = !target.writable || !!draft.pending;
  useLayoutEffect(() => {
    current.current = target.writable ? scope : "";
    return () => {
      current.current = "";
    };
  }, [scope, target.writable]);
  useLayoutEffect(() => {
    if (draft.focus) field.current?.focus({ preventScroll: true });
  }, [scope, draft.focus]);
  const send = () => {
    if (disabled) return;
    const live = () => current.current === scope;
    void sendSideChat(target, threadId, live).catch((error: unknown) => {
      if (live())
        notify({
          message: error instanceof Error ? error.message : "Your message could not be sent.",
          tone: "error",
        });
    });
  };
  return (
    <ComposerDock aria-label="Side chat composer">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        {draft.quotes.length > 0 && (
          <div className="max-h-28 overflow-y-auto overscroll-contain">
            {draft.quotes.map((quote, i) => (
              <AgentReplyTarget
                key={i}
                agentName={agentName}
                reply={quote}
                cancel={() => {
                  if (!draft.pending)
                    updateSideDraft(scope, {
                      ...draft,
                      quotes: draft.quotes.filter((_, index) => index !== i),
                    });
                }}
              />
            ))}
          </div>
        )}
        <Text wrap size="caption" tone="muted" className="mb-2">
          {!target.writable
            ? "You can read this chat but cannot send messages here."
            : branch
              ? "Messages go to this private workflow branch."
              : target.single
                ? threadId || draft.created
                  ? "Private side chat"
                  : "Sending starts a private side chat with this agent."
                : "People who can read this channel can also read this side chat."}
        </Text>
        <MessageComposer
          variant="dock"
          inputRef={field}
          inputProps={{
            "aria-label": "Message",
            value: draft.text,
            disabled,
            placeholder: branch ? "Message this branch" : "Ask on the side",
            onChange: (event) => updateSideDraft(scope, { ...draft, text: event.target.value }),
            onKeyDown: (event) => {
              if (event.nativeEvent.isComposing || event.keyCode === 229) return;
              if (
                composerSubmissionIntentForKey({
                  event,
                  sendShortcut,
                  prompt: event.currentTarget.value,
                })
              ) {
                event.preventDefault();
                send();
              }
            },
          }}
          end={
            <MessageComposerSend
              type="submit"
              label={
                threadId || draft.created
                  ? "Send"
                  : target.single
                    ? "Start private side chat"
                    : "Start side chat in channel"
              }
              disabled={!draft.text.trim() || disabled}
            />
          }
        />
      </form>
    </ComposerDock>
  );
}

export default function SideChatPane(props: { conversationId: string; agent: AgentProfile }) {
  const open = useSideThread((state) => state.open);
  const accountId = useAgentAccountId();
  const target = useContext(SideChatAccess);
  const parent = useContext(TaskParentContext);
  if (
    !target ||
    target.account !== accountId ||
    target.origin.agentId !== props.agent.id ||
    target.origin.threadId !== props.conversationId
  )
    return <EmptyState title="Open an agent thread to start a side chat" />;
  const active = open?.conversationId === props.conversationId ? open : null;
  if (
    active?.kind === "thread" &&
    active.frame &&
    (active.frame !== parent?.scope ||
      !workflowThread(target, target.origin.threadId, panelIdentity()) ||
      !workflowThread(target, active.threadId, panelIdentity()))
  )
    return <EmptyState title="Reopen this branch from its original workflow" />;
  const threadId = active?.kind === "thread" ? active.threadId : undefined;
  const previous = active?.kind === "draft" ? active.previousThreadId : undefined;
  if (!threadId)
    return (
      <section aria-label="Side chat" className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        {previous && (
          <FramedBar
            size="tools"
            start={
              <IconButton
                label="Back to previous side chat"
                onClick={() =>
                  useSideThread.getState().show({
                    kind: "thread",
                    threadId: previous,
                    frame: active?.kind === "draft" ? active.previousFrame : undefined,
                    conversationId: props.conversationId,
                  })
                }
              >
                <ArrowLeft />
              </IconButton>
            }
          >
            <Text tone="bright" size="control">
              New side chat
            </Text>
          </FramedBar>
        )}
        <div className={`flex min-h-0 flex-1 flex-col overflow-y-auto ${composerScrollClass}`}>
          <EmptyState title={`Ask ${props.agent.name} something on the side`} />
        </div>
        <Composer key={sideScope(target)} target={target} agentName={props.agent.name} />
      </section>
    );
  const branch = active?.kind === "thread" && !!active.frame;
  const title = branch ? "Workflow branch" : "Side chat";
  const place = sideChatPlace(target, threadId);
  if (!place) return <EmptyState title="This side chat is gone" />;
  return (
    <section aria-label={title} className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <>
            {branch && (
              <IconButton
                label="Back to tasks"
                onClick={() => {
                  if (useSideThread.getState().open !== active) return;
                  useSideThread.getState().close();
                  useSidePanel.getState().open("tasks");
                }}
              >
                <ArrowLeft />
              </IconButton>
            )}
            <Text size="control" tone="bright">
              {title}
            </Text>
          </>
        }
      >
        <SideThreadActions key={sideScope(target, threadId)} target={target} threadId={threadId} />
        <IconButton label="New side chat" onClick={() => useSideThread.getState().close()}>
          <Plus />
        </IconButton>
      </FramedBar>
      <AgentThreadConversation
        key={sideScope(target, threadId)}
        place={place}
        agent={props.agent}
        title={title}
        accountId={accountId}
        canSend={target.writable}
        onCreateThread={() => undefined}
        composer={() => (
          <Composer
            target={target}
            threadId={threadId}
            agentName={props.agent.name}
            branch={branch}
          />
        )}
      />
    </section>
  );
}
