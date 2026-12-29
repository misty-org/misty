import { useContext, useEffect, useLayoutEffect, useMemo, useRef, type ReactNode } from "react";
import { Folder, SquareArrowOutUpRight, Wrench } from "lucide-react";
import {
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  ErrorState,
  PaneLoading,
  Text,
  type ActionBarItem,
} from "@misty/ui";
import { AgentAvatar, chatToolInfo, sidePanelShown, useSidePanel } from "@/features/agents";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentConversationTranscript,
  ChatEndedNote,
  ProjectFolder,
  TurnAnswersContext,
  useChatEnded,
  useWaitingAgents,
  type TurnAnswers,
} from "@/features/agents/transcript";
import { useFavoriteEditor } from "@/features/agents/project_repository";
import {
  spaceWindow,
  useWorkspaceViewFocused,
  useWorkspaceViewShown,
} from "@/features/app-windows";
import type { OpenPage } from "@misty/work/runs/open_page";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useSessionDraft } from "./use_session_draft";
import { useWorkspaceConversation } from "./use_workspace_conversation";
import { parsePairedTarget } from "./execution_host_terminal";
import { moveSavedConversation } from "./session_saving";
import { selectThreadDevice, useSlashCommandMenu } from "@/features/agents/composer_controls";
import { useChatFiles } from "./chat_files";
import { ArchivedWorkspace, ArchivedWorkspaceBar } from "./ArchivedWorkspace";
import { ChatDeviceNotices } from "./ChatDeviceNotices";
import { useChatDeviceSwitchState } from "./use_chat_device_switch";
import { useChatReply } from "./use_chat_reply";
import { useSessionPrompts } from "./use_session_prompts";
import { takeWaitingDraft, useWaitingDraft } from "./work_draft";
import { useWorkComposerControls } from "./WorkComposerControls";
import { workspaceAgentProfile } from "./workspace_agent_profile";
import { ChatQuestions } from "./ChatQuestions";
import { PendingPromptBar } from "./PendingPromptBar";
import { useHostSession } from "./use_host_session";
import { useTranscriptScroll } from "./use_transcript_scroll";
import { useWorkspaceStructuredSession } from "./use_workspace_structured_session";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import { localPlatformInfo, supportsStructuredSession } from "./workspace_session_support";
import { ThreadComposer } from "./ThreadComposer";
import { WorkspacePromptQueue } from "./WorkspacePromptQueue";
import type { WorkspaceSession } from "./workspace_session_view";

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
  overview,
  panelActions,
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
  overview?: ReactNode;
  /** The page of Misty this chat stands beside. It has no toolkit or workspace of its own there. */
  page?: { note: ReactNode; read(): Promise<OpenPage | undefined> };
  /** What the panel itself offers, such as docking another chat beside it. */
  panelActions?: readonly ActionBarItem[];
}) {
  const { target } = session;
  const archived = useContext(ArchivedWorkspace);
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  const viewShown = useWorkspaceViewShown();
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
  const [draft, setDraft] = useSessionDraft(scope, workspaceId, target);
  const { files, setFiles, composer: fileProps } = useChatFiles(scope, workspaceId, target);
  const reply = useChatReply([scope, workspaceId, target], textareaRef, setDraft);
  const waitingDraft = useWaitingDraft(scope, workspaceId);
  useLayoutEffect(() => {
    if (waitingDraft === undefined || !viewShown || !structuredSupported) return;
    const text = takeWaitingDraft(scope, workspaceId);
    if (!text) return;
    setDraft((before) => (before.trim() ? `${before}\n\n${text}` : text));
    requestAnimationFrame(() => textareaRef.current?.focus());
  }, [scope, setDraft, structuredSupported, viewShown, waitingDraft, workspaceId]);
  const slashMenu = useSlashCommandMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    engine,
    folder: folder ?? "",
    // The commands listed here are this computer's own.
    disabled: !structuredSupported || remote,
  });
  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: structuredSupported,
    conversationId: effectiveConversationId,
    conversation: structured.conversation,
    working: structured.working,
    hasOlder: structured.hasOlder,
    loadOlder: structured.loadOlder,
  });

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
    runs: structured.runs,
    send: structured.sendPrompt,
    draft,
    setDraft,
    files,
    setFiles,
    reply,
    textareaRef,
  });

  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => true,
      answer: (runId, requestId, decision) => structured.answerApproval(runId, requestId, decision),
      notesInComposer: false,
      ...structured.questions,
    }),
    [structured],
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
  const editorRef = useRef(editor);
  editorRef.current = editor;

  const headerActions = useMemo<ActionBarItem[]>(() => {
    const items: ActionBarItem[] = [];
    if (editorFolder)
      items.push({
        id: "editor",
        icon: SquareArrowOutUpRight,
        label: "Open checkout in editor",
        priority: 2,
        onSelect: () => editorRef.current.begin(),
      });
    items.push(...(panelActions ?? []));
    items.push({
      id: "activity",
      icon: chatToolInfo.activity.icon,
      label: chatToolInfo.activity.name,
      priority: 4,
      pressed: overviewOpen,
      onSelect: () => useSidePanel.getState().toggleActivity(),
    });
    if (!sideShown || overviewOpen) {
      items.push({
        id: "tools",
        icon: Wrench,
        label: "Toolkit",
        priority: 3,
        pressed: false,
        onSelect: () => useSidePanel.getState().togglePanel(),
      });
    }
    return items;
  }, [editorFolder, overviewOpen, panelActions, sideShown]);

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
      reviewOwner={spaceId && account ? { account, spaceId, personal: false } : undefined}
      header={header}
      overview={overview}
    >
      {editor.dialog}
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]">
        {structuredSupported ? (
          <>
            <div
              ref={transcriptRef}
              data-slot="workspace-agent-chat-stream"
              onScroll={showEarlier}
              className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
            >
              <div className="flex min-h-full w-full shrink-0 flex-col gap-4">
                <ProjectFolder value={remoteFolder?.path ?? folder}>
                  <TurnAnswersContext.Provider value={turnAnswers}>
                    <AgentConversationTranscript
                      showCreate={false}
                      onCreate={() => {}}
                      onRunPlan={(planPrompt) => void deliverPrompt(planPrompt, false)}
                      onKeepPlanning={() => {}}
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
                        onReply: archived ? undefined : reply.onReply,
                        onEdit: archived ? undefined : reply.onEdit,
                        waitingAgents,
                      }}
                    />
                  </TurnAnswersContext.Provider>
                </ProjectFolder>
              </div>
            </div>
            {archived ? (
              <ComposerDock column>
                <ArchivedWorkspaceBar />
              </ComposerDock>
            ) : (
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
                <ThreadComposer
                  value={draft}
                  setDraft={setDraft}
                  {...fileProps}
                  textareaRef={textareaRef}
                  onKeyDown={slashMenu.onKeyDown}
                  popup={slashMenu.popup}
                  onSubmit={submitDraft}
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
                  placeholder={page ? "Ask about this page…" : "Ask anything…"}
                />
              </ComposerDock>
            )}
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
