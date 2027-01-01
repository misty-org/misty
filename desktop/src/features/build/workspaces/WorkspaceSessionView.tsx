import { useCallback, useEffect, useMemo, useRef, type ReactNode } from "react";
import {
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  ErrorState,
  PaneLoading,
  Text,
} from "@misty-ui/desktop";
import { AgentAvatar } from "@features/agents";
import { AgentWorkspaceFrame } from "@features/agents/workScreens";
import { ChatFind, workspaceSessionFindKey } from "@features/agents/chat-find";
import { engineDisplayName } from "@features/agents/engineCatalog";
import {
  AgentConversationTranscript,
  ChatEndedNote,
  ReviewDraftProvider,
  TurnAnswersContext,
  useChatEnded,
  useWaitingAgents,
  type TurnAnswers,
  MessageTurnActionsProvider,
  SideQuestionPanel,
} from "@features/agents/transcript";
import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import { hasChat } from "@misty/agent-kit/engines/engineNames";
import { useSetSessionDraft } from "./useSessionDraft";
import { useWorkspaceConversation } from "./useWorkspaceConversation";
import { moveSavedConversation } from "./sessionSaving";
import { selectThreadDevice } from "@features/agents/composerControls";
import { useChatFiles } from "./chatFiles";
import { resolveTargetDeviceChoice } from "./elsewhere/deviceHandoff";
import { ChatDeviceNotices } from "./ChatDeviceNotices";
import { useChatDeviceSwitchState } from "./useChatDeviceSwitch";
import { runRemoteSideQuestion, useChatReply, useTurnMessageActions } from "./UseChatReply";
import { useSessionPrompts } from "./useSessionPrompts";
import { useWorkComposerControls } from "./WorkComposerControls";
import { workspaceAgentProfile } from "./workspaceAgentProfile";
import { ChatQuestions } from "./ChatQuestions";
import { PendingPromptBar } from "./PendingPromptBar";
import { useHostSession } from "./useHostSession";
import { useTranscriptScroll } from "./useTranscriptScroll";
import { useWorkspaceStructuredSession } from "./useWorkspaceStructuredSession";
import { useWorkspaceStructuredSessionStore } from "./workspaceStructuredSessionStore";
import { localPlatformInfo } from "./workspaceSessionSupport";
import { WorkspacePromptQueue } from "./WorkspacePromptQueue";
import type { WorkspaceSession } from "./workspaceSessionViewHelpers";
import { WorkspaceSessionComposer } from "./WorkspaceSessionComposer";

/** One chat with an agent beside a page of Misty. It has no toolkit, folder or header of its own. */
export function WorkspaceSessionView({
  scope,
  account,
  spaceId,
  workspaceId,
  name,
  session,
  page,
}: {
  scope: string;
  account?: string;
  spaceId?: string;
  workspaceId: string;
  name: string;
  session: WorkspaceSession;
  page: {
    note: ReactNode;
    read(): Promise<OpenPage | undefined>;
    placeholder?: string;
  };
}) {
  const { target } = session;
  const viewerUserId = account || "local";
  const {
    registrySession,
    fromAnotherDevice,
    previousDeviceId,
    previousDeviceName,
    stillUploading,
    fallbackConversationId,
    effectiveConversationId,
  } = useWorkspaceConversation(workspaceId, target, viewerUserId);

  const engine = registrySession?.provider || session.provider || undefined;
  const structuredSupported = !engine || hasChat(engine);
  const given = registrySession?.agentName || session.title || "Agent";
  const agentLabel = engineDisplayName(engine || given);

  const profile = useMemo(
    () =>
      workspaceAgentProfile(workspaceId, agentLabel, {
        account,
        engine,
        spaceId: registrySession?.linkedSpaceId || spaceId || undefined,
      }),
    [account, engine, agentLabel, registrySession?.linkedSpaceId, spaceId, workspaceId],
  );

  useEffect(() => {
    if (registrySession?.sessionId && registrySession.sessionId !== fallbackConversationId) {
      useWorkspaceStructuredSessionStore
        .getState()
        .adoptConversation(fallbackConversationId, registrySession.sessionId);
      moveSavedConversation(fallbackConversationId, registrySession.sessionId);
    }
  }, [fallbackConversationId, registrySession?.sessionId]);

  const structured = useWorkspaceStructuredSession({
    conversationId: effectiveConversationId,
    workspaceId,
    title: name,
    spaceId: registrySession?.linkedSpaceId || spaceId || undefined,
    scope,
    viewerUserId,
    viewerName: "You",
    agentProfile: profile,
    agentLabel,
    engine,
    registrySessionId: registrySession?.sessionId,
    conversationName: given,
    savedIn: fromAnotherDevice ? "server" : structuredSupported ? "here" : "nowhere",
    readPage: page.read,
  });

  const hostSession = useHostSession(viewerUserId, workspaceId, effectiveConversationId);
  const waitingAgents = useWaitingAgents(hostSession);
  const endedMessage = useChatEnded(hostSession, structured.runs);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const chatRootRef = useRef<HTMLDivElement>(null);
  const setDraft = useSetSessionDraft(scope, workspaceId, target);
  const focusComposer = useCallback(() => {
    requestAnimationFrame(() => textareaRef.current?.focus());
  }, []);
  const { files, setFiles, composer: fileProps } = useChatFiles(scope, workspaceId, target);
  const reply = useChatReply([scope, workspaceId, target], textareaRef, setDraft);
  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: structuredSupported,
    conversationId: effectiveConversationId,
    conversation: structured.conversation,
    working: structured.working,
    hasOlder: structured.hasOlder,
    loadOlder: structured.loadOlder,
  });

  const targetElsewhere =
    resolveTargetDeviceChoice({
      conversationId: effectiveConversationId,
      registrySessionId: registrySession?.sessionId,
      scope,
    }).targetHost !== "local";

  const {
    pendingPrompt,
    sendingPending,
    deliverPrompt,
    sendPendingPrompt,
    submitDraft,
    retry,
    dismissPrompt,
  } = useSessionPrompts({
    target,
    enabled: structuredSupported,
    elsewhere: targetElsewhere,
    runs: structured.runs,
    send: structured.sendPrompt,
    setDraft,
    files,
    setFiles,
    reply,
    textareaRef,
  });

  const turnMessageActions = useTurnMessageActions({
    account: viewerUserId,
    conversationId: effectiveConversationId,
    workspaceId,
    runs: structured.runs,
    sendPrompt: (text) => deliverPrompt(text, false),
    disabled: !structuredSupported,
  });

  const answerApproval = structured.answerApproval;
  const structuredQuestions = structured.questions;
  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => true,
      answer: (runId, requestId, decision) => answerApproval(runId, requestId, decision),
      notesInComposer: false,
      ...structuredQuestions,
    }),
    [answerApproval, structuredQuestions],
  );

  const localDevice = useMemo(() => localPlatformInfo(), []);
  const deviceSwitch = useChatDeviceSwitchState({
    fromAnotherDevice,
    previousDeviceId,
    previousDeviceName,
    localDeviceLabel: localDevice.label,
    runs: structured.runs,
  });
  const { items: composerItems } = useWorkComposerControls({
    account: account ?? "",
    scope,
    conversationId: effectiveConversationId,
    engine: session.provider || profile.engine || undefined,
    localDevice,
    workspaceId,
    disabled: sendingPending,
  });

  return (
    <AgentWorkspaceFrame
      agent={profile}
      messages={structured.conversation?.messages}
      conversationId={effectiveConversationId}
      tools={false}
    >
      <div
        ref={chatRootRef}
        className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]"
      >
        {structuredSupported ? (
          <>
            <ChatFind
              findKey={workspaceSessionFindKey(workspaceId, effectiveConversationId)}
              rootRef={chatRootRef}
              active={false}
              hasOlder={structured.hasOlder}
              loadOlder={structured.loadOlder}
            />
            <div
              ref={transcriptRef}
              data-slot="workspace-agent-chat-stream"
              onScroll={showEarlier}
              className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
            >
              <div className="flex min-h-full w-full shrink-0 flex-col gap-4">
                <TurnAnswersContext.Provider value={turnAnswers}>
                  <MessageTurnActionsProvider value={turnMessageActions}>
                    <ReviewDraftProvider setDraft={setDraft} onDraftAdded={focusComposer}>
                      <AgentConversationTranscript
                        showCreate={false}
                        onCreate={() => {}}
                        emptyContent={
                          structured.loading ? (
                            <PaneLoading label="Loading conversation" />
                          ) : structured.problem ? (
                            <ErrorState
                              title="Couldn’t load this conversation"
                              line="Check your connection, then try again."
                              action={{ label: "Try again", onClick: structured.reload }}
                            />
                          ) : !pendingPrompt ? (
                            <div className="px-4">
                              <ChannelWelcome
                                mark={<AgentAvatar agent={profile} size="lg" />}
                                title={agentLabel}
                                line="This is the start of the conversation."
                              />
                            </div>
                          ) : null
                        }
                        view={{
                          personal: true,
                          conversation: structured.conversation,
                          agent: profile,
                          working: structured.working,
                          onRetry: retry,
                          onReply: reply.onReply,
                          onEdit: reply.onEdit,
                          waitingAgents,
                        }}
                      />
                    </ReviewDraftProvider>
                  </MessageTurnActionsProvider>
                </TurnAnswersContext.Provider>
              </div>
            </div>
            <ComposerDock column>
              <ChatDeviceNotices
                markerText={deviceSwitch.markerText}
                offlineBranchDevice={deviceSwitch.offlineBranchDevice}
                stillUploadingDevice={stillUploading ? previousDeviceName : undefined}
                uncommittedChanges={deviceSwitch.uncommittedChanges}
                onGoBackToOldDevice={
                  previousDeviceId
                    ? () =>
                        selectThreadDevice(
                          effectiveConversationId,
                          previousDeviceId,
                          previousDeviceName,
                        )
                    : undefined
                }
                onContinueWithoutFiles={deviceSwitch.dismissUncommitted}
              />
              <ChatEndedNote message={endedMessage} />
              <ChatQuestions conversationId={effectiveConversationId} name={profile.name} />
              <SideQuestionPanel
                conversationId={effectiveConversationId}
                workspaceId={workspaceId}
                account={viewerUserId}
                title={name}
                spaceId={registrySession?.linkedSpaceId || spaceId || undefined}
                engine={engine}
                agentId={profile.id}
                runs={structured.runs}
                mainWorking={structured.working}
                runRemote={runRemoteSideQuestion}
              />
              {pendingPrompt ? (
                <PendingPromptBar
                  prompt={pendingPrompt}
                  sending={sendingPending}
                  onSend={sendPendingPrompt}
                  onDismiss={dismissPrompt}
                />
              ) : null}
              <WorkspacePromptQueue
                conversationId={effectiveConversationId}
                queue={structured.queue}
                canSteer={Boolean(structured.activeRunId)}
                onReorder={structured.reorderQueue}
                onEdit={structured.editQueuedPrompt}
                onCancel={structured.cancelQueuedPrompt}
                onSteer={structured.steer}
              />
              {page.note}
              <WorkspaceSessionComposer
                scope={scope}
                workspaceId={workspaceId}
                target={target}
                conversationId={effectiveConversationId}
                engine={engine}
                hasFiles={files.length > 0}
                submitDraft={submitDraft}
                {...fileProps}
                textareaRef={textareaRef}
                working={structured.working}
                onStop={() => void structured.stop()}
                usage={{ conversationId: effectiveConversationId, engine }}
                busy={sendingPending && !structured.working}
                items={composerItems}
                attachedChips={reply.chip}
                placeholder={page.placeholder ?? "Ask about this page…"}
              />
            </ComposerDock>
          </>
        ) : (
          <div className="grid flex-1 place-items-center">
            <Text tone="muted" wrap>
              Misty can’t chat with {agentLabel}.
            </Text>
          </div>
        )}
      </div>
    </AgentWorkspaceFrame>
  );
}
