import type { ReactNode } from "react";

/** The chat frame and composer, plain enough to drive a Bot's thread by hand. */
export async function agentsMock() {
  const { Gauge } = await import("lucide-react");
  const panelState = {
    activity: true,
    toggleActivity: () => {},
    togglePanel: () => {},
  };
  const useSidePanel = Object.assign(
    (select: (s: typeof panelState) => unknown) => select(panelState),
    { getState: () => panelState },
  );
  return {
    MistyMarkdown: ({ children }: { children: string }) => <div>{children}</div>,
    AgentWorkspaceFrame: ({
      header,
      activityContent,
      children,
    }: {
      header?: ReactNode;
      activityContent?: ReactNode;
      children: ReactNode;
    }) => (
      <div data-testid="agent-workspace-frame">
        {header}
        {children}
        {activityContent}
      </div>
    ),
    DraftDictation: () => null,
    chatToolInfo: { activity: { name: "Activity", icon: Gauge } },
    sidePanelShown: () => false,
    useSidePanel,
    MistyComposer: ({
      value,
      onChange,
      onSubmit,
      placeholder,
      disabled,
      busy,
      end,
    }: {
      value: string;
      onChange(v: string): void;
      onSubmit(): void;
      placeholder?: string;
      disabled?: boolean;
      busy?: boolean;
      end?: ReactNode;
    }) => (
      <form
        data-testid="misty-composer"
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit();
        }}
      >
        <input
          aria-label="Bot composer"
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value)}
        />
        {end}
        <button type="submit" disabled={disabled || busy}>
          Send composer
        </button>
      </form>
    ),
  };
}

/** The transcript as its messages and the approvals waiting in them. */
export async function transcriptMock() {
  const { useTurnAnswers } = await import("@/features/agents/turns/turn_answers");
  const { useTurnItemsStore: turnStore } = await import("@/features/agents/turns/turn_items_store");
  const { itemList } = await import("@misty/work/turns/turn_items");
  return {
    AgentConversationTranscript: ({
      view,
      emptyContent,
    }: {
      view: {
        conversation?: {
          messages: Array<{
            id: string;
            role: string;
            content: string;
            state?: string;
            invocationId?: string;
          }>;
        };
        working?: boolean;
      };
      emptyContent?: ReactNode;
    }) => {
      const turnAnswers = useTurnAnswers();
      const byRun = turnStore((s) => s.byRun);
      if (!view.conversation?.messages.length) {
        return <div data-testid="agent-transcript-empty">{emptyContent}</div>;
      }
      return (
        <div
          data-testid="agent-conversation-transcript"
          data-working={String(Boolean(view.working))}
        >
          {view.conversation.messages.map((msg) => {
            const items = itemList(msg.invocationId ? byRun[msg.invocationId] : undefined);
            const approvals = items.filter((item) => item.type === "approval_request");
            return (
              <div key={msg.id} data-role={msg.role} data-state={msg.state}>
                <span>{msg.content}</span>
                {approvals.map((item) =>
                  item.type === "approval_request" && !item.answer ? (
                    <div key={item.id} data-testid={`inline-approval-${item.requestId}`}>
                      <span>{item.prompt}</span>
                      <button
                        type="button"
                        onClick={() =>
                          void turnAnswers.answer(msg.invocationId!, item.requestId, {
                            decision: "allow_once",
                          })
                        }
                      >
                        Approve once
                      </button>
                    </div>
                  ) : null,
                )}
              </div>
            );
          })}
        </div>
      );
    },
  };
}
