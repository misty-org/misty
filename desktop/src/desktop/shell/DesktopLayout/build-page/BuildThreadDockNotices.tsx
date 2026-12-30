import { useMemo } from "react";
import { openLinkedTerminal, useSidePanel, type TerminalAgentId } from "@/features/agents";
import {
  ChatEndedNote,
  type useChatEnded,
  GoalPanel,
  SideQuestionPanel,
  AgentProposalAndSecretCards,
} from "@/features/agents/transcript";
import { MachineLine } from "./machine/MachineLine";
import { SharedChatTypingBar } from "./shared/SharedChatTypingBar";
import { updateBuildThread, type BuildThread } from "./build_threads";
import { WorktreeSetupCard } from "./WorktreeSetupCard";
import { AgentVoiceCallBar } from "@/features/agents/voice_calls";
import { showWorkspaceShell } from "./workspaces/workspace_terminals";
import { RoutingCountdownCard } from "@/features/agents/routing";
import { LowUsageBanner } from "@/desktop/shell/DesktopLayout/bottom-bar/LowUsageBanner";
import { BuildAgentReadinessBanner } from "./BuildAgentReadinessBanner";
import { LoopBar } from "./composer/LoopBar";
import { SwarmBar } from "./swarm/SwarmBar";
import { ChatLimitBar } from "./list/ChatLimit";
import type { useBuildThreadSender } from "./use_build_thread_send";
import { ThreadDeviceNotices } from "./workspaces/ChatDeviceNotices";
import { ChatQuestions } from "./workspaces/ChatQuestions";
import { runRemoteSideQuestion } from "./workspaces/UseChatReply";
import type { useWorkspaceAgentLauncher } from "./workspaces/use_workspace_agent_launcher";
import type { useWorkspaceStructuredSession } from "./workspaces/use_workspace_structured_session";
import type { workspaceAgentProfile } from "./workspaces/workspace_agent_profile";
import { localPlatformInfo } from "./workspaces/workspace_session_support";
import { WorkspacePromptQueue } from "./workspaces/WorkspacePromptQueue";

/** What stands between a thread's messages and its composer: questions, bars, the queue and notices. */
export function BuildThreadDockNotices({
  account,
  scope,
  thread,
  folder,
  spaceId,
  structured,
  sender,
  launcher,
  engine,
  engineLabel,
  profile,
  canAct,
  endedMessage,
  typing,
  onOpenModelPicker,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  folder?: string;
  spaceId?: string;
  structured: ReturnType<typeof useWorkspaceStructuredSession>;
  sender: ReturnType<typeof useBuildThreadSender>;
  launcher: ReturnType<typeof useWorkspaceAgentLauncher>;
  engine?: TerminalAgentId;
  engineLabel: string;
  profile: ReturnType<typeof workspaceAgentProfile>;
  canAct: boolean;
  /** Why the chat ended, if its agent stopped. */
  endedMessage: ReturnType<typeof useChatEnded>;
  /** Who else is typing, in a chat other people may work in. */
  typing?: string[];
  onOpenModelPicker(): void;
}) {
  const localDevice = useMemo(() => localPlatformInfo(), []);
  return (
    <>
      <ThreadDeviceNotices
        sessionId={thread.id}
        scope={scope}
        folder={folder}
        runs={structured.runs}
        localDeviceLabel={localDevice.label}
      />
      <MachineLine scope={scope} thread={thread} />
      <ChatEndedNote message={endedMessage} />
      {typing ? <SharedChatTypingBar names={typing} /> : null}
      <AgentVoiceCallBar
        conversationId={thread.id}
        agentName={profile.name}
        messages={structured.conversation?.messages}
        disabled={!canAct}
        onSendMessage={(msg) => sender.deliverPrompt(msg)}
      />
      <AgentProposalAndSecretCards
        conversationId={thread.id}
        messages={structured.conversation?.messages}
        onSendFollowup={(msg) => void sender.deliverPrompt(msg)}
      />
      <ChatQuestions conversationId={thread.id} name={profile.name} />
      <SideQuestionPanel
        conversationId={thread.id}
        workspaceId={thread.id}
        account={account || "local"}
        title={thread.title}
        folder={folder}
        spaceId={spaceId}
        engine={engine}
        agentId={profile.id}
        runs={structured.runs}
        mainWorking={structured.working}
        runRemote={runRemoteSideQuestion}
      />
      <GoalPanel
        conversationId={thread.id}
        engine={engine}
        hostId={launcher.elsewhere?.hostId}
        working={structured.working}
        canAct={canAct}
        onSend={(text) => void sender.deliverPrompt(text)}
      />
      <SwarmBar
        thread={thread}
        canAct={canAct}
        onSend={(text) => void sender.deliverPrompt(text, { draft: text, files: [] })}
      />
      <LoopBar
        conversationId={thread.id}
        hostId={launcher.elsewhere?.hostId}
        working={structured.working}
        canAct={canAct}
        onSend={(text) => void sender.deliverPrompt(text)}
      />
      <ChatLimitBar
        thread={thread}
        onGoOn={(why) => {
          const last = structured.runs.at(-1);
          const words = JSON.stringify(why).slice(1, -1);
          const refused =
            last?.status === "failed" &&
            !last.run.files?.length &&
            last.events.some((event) => JSON.stringify(event.payload).includes(words));
          if (refused) void structured.sendPrompt(last.run.prompt);
          else if (structured.queue[0] && !structured.working)
            void structured.sendQueuedItem(structured.queue[0].id);
        }}
      />
      <WorkspacePromptQueue
        conversationId={thread.id}
        queue={structured.queue}
        canSteer={Boolean(structured.activeRunId)}
        onReorder={structured.reorderQueue}
        onEdit={structured.editQueuedPrompt}
        onCancel={structured.cancelQueuedPrompt}
        onSteer={structured.steer}
      />
      <BuildAgentReadinessBanner
        engine={engine}
        engineLabel={engineLabel}
        hasInstalledAgents={launcher.options.length > 0}
        loading={Boolean(launcher.loading)}
        elsewhere={launcher.elsewhere}
        onRecheck={() => launcher.discover(true)}
      />
      {sender.setupProgress ? (
        <WorktreeSetupCard
          setup={sender.setupProgress}
          onRetry={sender.retrySetup}
          onContinueAnyway={sender.continueDespiteSetupFailure}
          onDismiss={sender.dismissSetup}
          onOpenTerminal={() => {
            const target = sender.setupProgress?.worktreePath;
            if (!target) return;
            void openLinkedTerminal(scope, target, () => true).then((id) => {
              if (!id) return;
              showWorkspaceShell(scope, thread.id, {
                id,
                title: "Setup terminal",
                folder: target,
              });
              useSidePanel.getState().open("terminal");
            });
          }}
        />
      ) : null}
      <RoutingCountdownCard />
      <LowUsageBanner
        account={account}
        conversationId={thread.id}
        engine={engine}
        hostId={launcher.elsewhere?.hostId}
        engineOptions={launcher.options}
        onSelectEngine={(next) => updateBuildThread(scope, thread.id, { engine: next }, false)}
        onOpenModelPicker={onOpenModelPicker}
      />
    </>
  );
}
