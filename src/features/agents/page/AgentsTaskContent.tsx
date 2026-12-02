import { useEffect, useState } from "react";
import { ChatStart } from "./ChatStart";
import { needsDefaultEngine, openEngineSettings } from "@/features/agents/engines/engine_needed";
import { ErrorNotice } from "@/features/agents/conversations/ErrorNotice";
import { AgentWorkspaceConversation } from "@/features/agents/conversations/view/AgentWorkspaceConversation";
import { AgentConversationHeading, AgentStudioBar } from "./AgentConversationHeading";
import type { AgentsPageActions, AgentsPageView } from "./agents_page_actions";
import type { AgentsPageState } from "./use_agents_page_state";
import { AgentBrowserPip } from "@/features/agents/agent-browser/AgentBrowserPip";
import { setBrowserExpanded } from "@/features/agents/agent-browser/agent_browser_store";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { agentCallsHost } from "@/features/agents/calls/agent_calls_host";
import { conversationClass } from "@/features/agents/conversations/view/conversation_class";
import { ChatShownContext } from "@/features/agents/conversations/state/chat_shown";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { AgentProfile } from "@/shared/schemas";

const keptChats = 3;

type KeptChat = {
  key: string;
  agent: AgentProfile;
  revision: number;
  conversationId: string;
};

function pickChat(
  kept: KeptChat[],
  agent: AgentProfile | undefined,
  revision: number,
  target: string,
  freshKey: string,
): string {
  const held = agent ? kept.find((chat) => chat.agent.id === agent.id) : undefined;
  if (!held) return freshKey;
  if (held.revision === revision && (held.conversationId === target || !held.conversationId))
    return held.key;
  if (held.revision !== revision && held.conversationId === target) return held.key;
  return freshKey;
}

function useKeptChats(
  agent: AgentProfile | undefined,
  revision: number,
  activeConversationId: string,
  freshKey: string,
) {
  const [kept, setKept] = useState<KeptChat[]>([]);
  const ownerOfActive = useMistyStore(
    (state) =>
      state.conversations.find((chat) => chat.id === activeConversationId)?.agentId ?? "",
  );
  const held = agent ? kept.find((chat) => chat.agent.id === agent.id) : undefined;
  const belongsElsewhere = Boolean(
    activeConversationId && agent && ownerOfActive && ownerOfActive !== agent.id,
  );
  const target = belongsElsewhere ? (held?.conversationId ?? "") : activeConversationId;
  const activeKey = pickChat(kept, agent, revision, target, freshKey);
  useEffect(() => {
    if (!agent) return;
    setKept((list) => {
      const same = list[0];
      if (
        same &&
        same.key === activeKey &&
        same.agent === agent &&
        same.revision === revision &&
        same.conversationId === target
      )
        return list;
      const rest = list.filter((chat) => chat.agent.id !== agent.id && chat.key !== activeKey);
      return [{ key: activeKey, agent, revision, conversationId: target }, ...rest].slice(
        0,
        keptChats + 1,
      );
    });
  }, [agent, revision, target, activeKey]);
  const account = freshKey.slice(0, freshKey.indexOf(":") + 1);
  const hidden = kept.filter((chat) => chat.key !== activeKey && chat.key.startsWith(account));
  return { activeKey, target, hidden };
}

const chatColumnClass =
  "agents-chat relative flex min-h-0 min-w-90 flex-1 flex-col overflow-hidden " +
  "[&>:not(.agent-conversation)]:shrink-0";

export function AgentsTaskHeader({
  state,
  view,
}: {
  state: AgentsPageState;
  view: AgentsPageView;
}) {
  if (!view.showWorkspace)
    return (
      <AgentConversationHeading
        conversation={state.conversation}
        agent={state.profile}
        disabled={view.disabled}
      />
    );
  return (
    <AgentStudioBar
      agent={state.profile}
      conversation={state.conversation}
      disabled={view.disabled}
      callable
    />
  );
}

type AgentsTaskContentProps = {
  state: AgentsPageState;
  actions: AgentsPageActions;
};

export function AgentsTaskContent({ state, actions }: AgentsTaskContentProps) {
  const {
    user,
    error,
    load,
    profile,
    voiceRef,
    setVoiceState,
    chatRevision,
    activeConversationId,
    conversationSpaceId,
    draftSeed,
    guard,
  } = state;
  const { create } = actions;
  const CallSplit = agentCallsHost.maybe()?.Split;
  const { activeKey, target, hidden } = useKeptChats(
    profile,
    chatRevision,
    activeConversationId,
    `${user?.id}:${profile?.id}:${conversationSpaceId}:${chatRevision}`,
  );
  const chats = [
    { key: activeKey, shown: true, agent: profile, conversationId: target },
    ...hidden.map((chat) => ({
      key: chat.key,
      shown: false,
      agent: chat.agent,
      conversationId: chat.conversationId,
    })),
  ].sort((a, b) => a.key.localeCompare(b.key));
  const conversation = chats.map((chat) => (
    <div key={chat.key} className={chat.shown ? "contents" : undefined} hidden={!chat.shown}>
      <ChatShownContext.Provider value={chat.shown}>
        <AgentWorkspaceConversation
          agent={chat.agent}
          conversationId={chat.conversationId}
          spaceId={conversationSpaceId}
          accountId={user.id}
          initialDraft={
            chat.shown && !activeConversationId && draftSeed.agentId === profile?.id
              ? draftSeed.text
              : ""
          }
          voiceControlRef={chat.shown ? voiceRef : undefined}
          onVoiceStateChange={chat.shown ? setVoiceState : undefined}
          onDraftStateChange={chat.shown ? guard.setConversationStatus : undefined}
          emptyContent={chat.agent ? <ChatStart agent={chat.agent} /> : undefined}
          onCreate={create}
          onNewChat={() => chat.agent && actions.select(chat.agent.id, true)}
        />
      </ChatShownContext.Provider>
    </div>
  ));
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col in-data-[settings-open=true]:mr-105">
      <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden [container:agents-body/size]">
        <div className={chatColumnClass} data-file-drop-area="">
          <ErrorNotice
            message={error}
            action={
              needsDefaultEngine(error)
                ? { label: "Open engine settings", onSelect: openEngineSettings }
                : { label: "Retry", onSelect: () => void load(user.id) }
            }
          />
          <AgentBrowserPip
            conversationId={chatKey(activeConversationId)}
            onDock={() => setBrowserExpanded(chatKey(activeConversationId), true)}
          />
          {CallSplit ? (
            <div className={conversationClass}>
              <CallSplit conversationId={activeConversationId}>{conversation}</CallSplit>
            </div>
          ) : (
            conversation
          )}
        </div>
      </div>
    </div>
  );
}
