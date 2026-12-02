import { useState } from "react";
import {
  Button,
  ComposerDock,
  composerScrollClass,
  EmptyState,
  MessageComposer,
  MessageComposerSend,
  notify,
  PaneLoading,
  SidePanel,
  SidePanelHeader,
  Text,
  ToolList,
  ToolRow,
  type FramedPageColumn,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { useCompanionState } from "@/features/agents/tutor/cursor/companion_state";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { AgentConversationView } from "./AgentConversationView";
import { submitWorkspaceMessage } from "./conversation_send";
import { endedState, useEngineTurnStore, type EngineHelper } from "./engine/engine_turn_store";
import { helperName, mistyHelper } from "./engine/EngineHelpers";
import { sideThreadKey, useSideThread, type SideThread } from "./side_thread";

type HelperThreadRef = Extract<SideThread, { kind: "helper" }>;
type BranchThreadRef = Extract<SideThread, { kind: "thread" }>;

const stepStates = { running: "running", completed: "done", failed: "failed" } as const;

const close = () => useSideThread.getState().close();

export function useAgentSideColumn(
  conversationId: string,
  agent: AgentProfile | undefined,
): FramedPageColumn | null {
  const open = useSideThread((state) => state.open);
  if (!open || open.conversationId !== conversationId) return null;
  return {
    id: open.kind === "helper" ? "helper" : "thread",
    label: "Resize the thread",
    width: 400,
    narrow: "cover",
    content:
      open.kind === "helper" ? (
        <HelperThread key={sideThreadKey(open)} thread={open} />
      ) : (
        <BranchThread key={sideThreadKey(open)} thread={open} agent={agent} />
      ),
  };
}

function HelperThread({ thread }: { thread: HelperThreadRef }) {
  const fromEngine = useEngineTurnStore((state) =>
    thread.runId
      ? state.byRun[thread.runId]?.helpers.find((helper) => helper.id === thread.helperId)
      : undefined,
  );
  const subagent = useMistyStore((state) =>
    state.conversations
      .find((conversation) => conversation.id === thread.conversationId)
      ?.messages.find((message) => message.id === thread.messageId)
      ?.subagents?.find((child) => child.invocationId === thread.helperId),
  );
  const helper = fromEngine ?? (subagent ? mistyHelper(subagent) : undefined);
  const [stopping, setStopping] = useState(false);
  const stop = async () => {
    setStopping(true);
    await aiSurfaceAPI.cancelInvocation(thread.helperId).catch(() => {
      setStopping(false);
      notify({ message: "Couldn't stop that helper. Try again.", tone: "error" });
    });
  };
  return (
    <SidePanel label="Helper" name={helper ? helperName(helper) : "Helper"} onClose={close}>
      {subagent && helper && !endedState(helper.state) ? (
        <SidePanelHeader>
          <Button size="sm" disabled={stopping} onClick={() => void stop()}>
            Stop
          </Button>
        </SidePanelHeader>
      ) : null}
      {helper ? (
        <HelperBody helper={helper} />
      ) : (
        <EmptyState title="This helper is gone" line="Its turn is no longer here." />
      )}
    </SidePanel>
  );
}

function HelperBody({ helper }: { helper: EngineHelper }) {
  const summary = helper.summary?.trim();
  if (!helper.steps.length && !summary)
    return endedState(helper.state) ? (
      <Text as="p" size="control" tone="muted" wrap className="m-0 px-4 py-3">
        This helper reported nothing back.
      </Text>
    ) : (
      <PaneLoading label="Waiting for the helper" />
    );
  return (
    <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-4 py-3">
      {helper.steps.length ? (
        <ToolList label="Steps">
          {helper.steps.map((step) => (
            <li key={step.id}>
              <ToolRow name={step.name} target={step.detail} state={stepStates[step.state]} />
            </li>
          ))}
        </ToolList>
      ) : null}
      {summary ? (
        <Text bare as="div" tone="default" className="mt-3 first:mt-0">
          <MistyMarkdown size="body">{summary}</MistyMarkdown>
        </Text>
      ) : null}
    </div>
  );
}

function BranchThread({
  thread,
  agent,
}: {
  thread: BranchThreadRef;
  agent: AgentProfile | undefined;
}) {
  const conversation = useMistyStore((state) =>
    state.conversations.find((item) => item.id === thread.threadId),
  );
  const working = useMistyStore((state) => {
    const latest = state.conversations
      .find((item) => item.id === thread.threadId)
      ?.messages.findLast((message) => message.role === "assistant");
    return latest?.state === "pending" || latest?.state === "streaming";
  });
  const [text, setText] = useState("");
  const sendable = Boolean(agent?.enabled) && !working;
  const send = async (typed: string) => {
    const prompt = typed.trim();
    if (!prompt || !sendable || !conversation) return;
    setText("");
    await submitWorkspaceMessage(
      prompt,
      [],
      conversation.id,
      false,
      useCompanionState.getState().presentation,
    ).catch((error: unknown) =>
      notify({ message: error instanceof Error ? error.message : String(error), tone: "error" }),
    );
  };
  if (!conversation)
    return (
      <SidePanel label="Thread" name="Thread" onClose={close}>
        <EmptyState title="This thread is gone" line="It was removed." />
      </SidePanel>
    );
  return (
    <SidePanel label="Thread" name={conversation.title || "Thread"} onClose={close}>
      <section aria-label="Thread" className="flex min-h-0 flex-1 flex-col">
        <div
          className={`misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto ${composerScrollClass}`}
        >
          <AgentConversationView
            conversation={conversation}
            agent={agent}
            working={working}
            onRetry={(prompt) => void send(prompt)}
          />
        </div>
        <ComposerDock aria-label="Thread composer">
          <form
            onSubmit={(event) => {
              event.preventDefault();
              void send(text);
            }}
          >
            <MessageComposer
              variant="dock"
              inputProps={{
                "aria-label": "Message",
                value: text,
                placeholder: `Message ${agent?.name || "the agent"}`,
                onChange: (event) => setText(event.target.value),
                onKeyDown: (event) => {
                  if (event.nativeEvent.isComposing || event.keyCode === 229) return;
                  if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    void send(text);
                  }
                },
              }}
              end={
                <MessageComposerSend
                  type="submit"
                  label="Send"
                  disabled={!text.trim() || !sendable}
                />
              }
            />
          </form>
        </ComposerDock>
      </section>
    </SidePanel>
  );
}
