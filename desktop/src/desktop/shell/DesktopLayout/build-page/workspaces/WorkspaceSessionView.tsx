import { useCallback, useEffect, useMemo, useRef, type ReactNode } from "react";
import { Folder } from "lucide-react";
import {
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  ErrorState,
  PaneLoading,
  Text,
} from "@misty/ui";
import { AgentAvatar } from "@/features/agents";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import { ChatFind, workspaceSessionFindKey } from "@/features/chat-find";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentConversationTranscript,
  ChatEndedNote,
  ProjectFolder,
  ReviewDraftProvider,
  TurnAnswersContext,
  useChatEnded,
  useWaitingAgents,
  type TurnAnswers,
  MessageTurnActionsProvider,
  SideQuestionPanel,
} from "@/features/agents/transcript";
import { useFavoriteEditor } from "@/features/agents/project_repository";
import { spaceWindow, useWorkspaceViewFocused } from "@/features/app-windows";
import type { OpenPage } from "@misty/work/runs/open_page";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useSetSessionDraft } from "./use_session_draft";
import { useWorkspaceConversation } from "./use_workspace_conversation";
import { parsePairedTarget } from "./execution_host_terminal";
import { moveSavedConversation } from "./session_saving";
import { selectThreadDevice } from "@/features/agents/composer_controls";
import { useChatFiles } from "./chat_files";
import { resolveTargetDeviceChoice } from "./elsewhere/device_handoff";
import { ChatDeviceNotices } from "./ChatDeviceNotices";
import { useChatDeviceSwitchState } from "./use_chat_device_switch";
import { runRemoteSideQuestion, useChatReply, useTurnMessageActions } from "./UseChatReply";
import { useSessionPrompts } from "./use_session_prompts";
import { useWorkComposerControls } from "./WorkComposerControls";
import { workspaceAgentProfile } from "./workspace_agent_profile";
import { ChatQuestions } from "./ChatQuestions";
import { PendingPromptBar } from "./PendingPromptBar";
import { useHostSession } from "./use_host_session";
import { useTranscriptScroll } from "./use_transcript_scroll";
import { useWorkspaceStructuredSession } from "./use_workspace_structured_session";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import { localPlatformInfo, supportsStructuredSession } from "./workspace_session_support";
import { WorkspacePromptQueue } from "./WorkspacePromptQueue";
import type { WorkspaceSession } from "./workspace_session_view";
import { WorkspaceSessionComposer } from "./WorkspaceSessionComposer";
import { useSessionHeaderActions } from "./use_session_header_actions";

/** One chat with an agent, with Misty's composer and tools. */
export function WorkspaceSessionView({
  tabs,
  scope,
  account,
  spaceId,
  workspaceId,
  name,
  folder,
  session,
  page,
}: {
  tabs: ReactNode;
  scope: string;
  account?: string;
  spaceId?: string;
  workspaceId: string;
  name: string;
  folder?: string;
  session: WorkspaceSession;
  /** The page of Misty this chat stands beside. It has no toolkit or workspace of its own there. */
  page?: {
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
  const paired = parsePairedTarget(target);
  const remoteFolder = parseRemoteFolder(folder);
  const remote = Boolean(remoteFolder);
  const structuredSupported = supportsStructuredSession(session, registrySession, paired);

  const engine = registrySession?.provider || session.provider || undefined;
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
    folder,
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
    readPage: page?.read,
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
    remote ||
    resolveTargetDeviceChoice({
      conversationId: effectiveConversationId,
      registrySessionId: registrySession?.sessionId,
      folder,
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
    elsewhere: false,
    remote: targetElsewhere,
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
    folder,
    runs: structured.runs,
    sendPrompt: (text) => deliverPrompt(text, false),
    disabled: !structuredSupported,
    truncateDisabled: remote,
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
  const reviewOwner = useMemo(
    () => (spaceId && account ? { account, spaceId, personal: false } : undefined),
    [account, spaceId],
  );

  // Only the workspace on screen may open its folder, so a hidden tab never answers the shortcut.
  const viewFocused = useWorkspaceViewFocused();
  const editorFolder = !paired && !remote && viewFocused ? folder : undefined;
  const editor = useFavoriteEditor({
    account: account ?? "",
    space: spaceWindow().spaceId,
    scope: editorFolder ? JSON.stringify([scope, workspaceId, editorFolder]) : "",
    focused: () => !!editorFolder,
    current: () => !!editorFolder,
    resolve: async () => editorFolder ?? "",
  });
  const headerActions = useSessionHeaderActions(editorFolder ? editor.begin : undefined);
  const localDevice = useMemo(() => localPlatformInfo(), []);
  const deviceSwitch = useChatDeviceSwitchState({
    fromAnotherDevice,
    previousDeviceId,
    previousDeviceName,
    localDeviceLabel: localDevice.label,
    folder,
    runs: structured.runs,
  });
  const {
    items: composerItems,
    device,
    deviceReadiness,
  } = useWorkComposerControls({
    account: account ?? "",
    scope,
    conversationId: effectiveConversationId,
    engine: session.provider || profile.engine || undefined,
    localDevice,
    folder,
    workspaceId,
    disabled: sendingPending,
  });

  const header = page ? undefined : (
    <ChannelHeader
      name={name}
      navigation={tabs}
      actionsLabel="Workspace tools"
      actions={headerActions}
    />
  );

  return (
    <AgentWorkspaceFrame
      agent={profile}
      messages={structured.conversation?.messages}
      conversationId={effectiveConversationId}
      channelId={effectiveConversationId}
      channelName={registrySession?.agentName || name}
      workingFolder={folder}
      tools={!page}
      reviewOwner={reviewOwner}
      header={header}
    >
      {editor.dialog}
      <div
        ref={chatRootRef}
        className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]"
      >
        {structuredSupported ? (
          <>
            <ChatFind
              findKey={workspaceSessionFindKey(workspaceId, effectiveConversationId)}
              rootRef={chatRootRef}
              active={viewFocused && !page}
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
                <ProjectFolder value={remoteFolder?.path ?? folder}>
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
                </ProjectFolder>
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
                folder={folder}
                spaceId={registrySession?.linkedSpaceId || spaceId || undefined}
                engine={engine}
                agentId={profile.id}
                runs={structured.runs}
                mainWorking={structured.working}
                runRemote={runRemoteSideQuestion}
              />
              {structuredSupported && pendingPrompt ? (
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
              {page?.note}
              <WorkspaceSessionComposer
                scope={scope}
                workspaceId={workspaceId}
                target={target}
                conversationId={effectiveConversationId}
                engine={engine}
                folder={folder}
                slashDisabled={!structuredSupported || remote}
                hasFiles={files.length > 0}
                submitDraft={submitDraft}
                {...fileProps}
                textareaRef={textareaRef}
                working={structured.working}
                onStop={() => void structured.stop()}
                usage={{
                  conversationId: effectiveConversationId,
                  engine,
                  hostId: remoteFolder?.hostId,
                }}
                busy={sendingPending && !structured.working}
                sendBlocked={!page && !deviceReadiness.canSend}
                items={composerItems}
                path={page ? undefined : [device, { id: "place", icon: Folder, label: name }]}
                attachedChips={reply.chip}
                placeholder={page ? (page.placeholder ?? "Ask about this page…") : "Ask anything…"}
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
