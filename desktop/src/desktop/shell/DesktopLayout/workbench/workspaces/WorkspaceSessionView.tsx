import { useContext, useEffect, useLayoutEffect, useMemo, useRef, type ReactNode } from "react";
import { ArrowLeft, Square, SquareArrowOutUpRight, Wrench } from "lucide-react";
import {
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  ErrorState,
  FramedBar,
  IconButton,
  PaneLoading,
  Text,
  notify,
  type ActionBarItem,
} from "@misty/ui";
import {
  AgentAvatar,
  DraftDictation,
  MistyComposer,
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
} from "@/features/agents";
import { ToolHostContext } from "@/features/agents/tool_host";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentTypingLine,
  AgentConversationTranscript,
  ProjectFolder,
  TurnAnswersContext,
  type TurnAnswers,
} from "@/features/agents/transcript";
import { useFavoriteEditor } from "@/features/agents/project_repository";
import {
  spaceWindow,
  useWorkspaceViewFocused,
  useWorkspaceViewShown,
} from "@/features/app-windows";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useSessionDraft } from "./use_session_draft";
import { useWorkspaceConversation } from "./use_workspace_conversation";
import { parsePairedTarget } from "./execution_host_terminal";
import { moveSavedConversation } from "./session_saving";
import { selectThreadDevice, useSlashCommandMenu } from "@/features/agents/composer_controls";
import { useChatFiles } from "./chat_files";
import { ChatDeviceNotices } from "./ChatDeviceNotices";
import { useChatDeviceSwitchState } from "./use_chat_device_switch";
import { useSessionPrompts } from "./use_session_prompts";
import { takeWaitingDraft, useWaitingDraft } from "./work_draft";
import { useWorkComposerControls } from "./WorkComposerControls";
import { workspaceAgentProfile } from "./workspace_agent_profile";
import { TerminalAgentPane } from "./TerminalAgentPane";
import { useOpenedAsTerminal } from "./agent_terminal_tabs";
import { PendingPromptBar } from "./PendingPromptBar";
import { useTranscriptScroll } from "./use_transcript_scroll";
import { useWorkspaceStructuredSession } from "./use_workspace_structured_session";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import { localPlatformInfo, supportsStructuredSession } from "./workspace_session_support";
import { WorkspacePromptQueue } from "./WorkspacePromptQueue";
import { isScopedTerminalId } from "./RetainedTerminals";
import {
  clearWorkspacePrompt,
  leaveWorkspaceSession,
  type WorkspaceSession,
} from "./workspace_session_view";

/** One running agent or terminal, rendering structured agent transcripts with Misty's composer and tools. */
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
  terminal,
  panelActions,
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
  /**
   * The agent's own terminal, for a tab opened as one (the agent's CLI in place of the chat).
   * Without it such a session points to where its terminal is shown instead.
   */
  terminal?: ReactNode;
  /** What the panel itself offers, such as docking another chat beside it. */
  panelActions?: readonly ActionBarItem[];
}) {
  const { kind, target } = session;
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  // The Editor draws the tools as its own blocks, so its chat offers no Toolkit.
  const hosted = useContext(ToolHostContext) !== null;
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
  const agent = kind === "agent";
  const paired = parsePairedTarget(target);
  const remoteFolder = parseRemoteFolder(folder);
  const remote = Boolean(remoteFolder);
  const ownsTerminal = agent && !paired && isScopedTerminalId(target);
  // A tab is the chat or the agent's own CLI, whichever it was opened as. That is remembered
  // for the terminal, so the tab comes back the same way from the sidebar or after a restart.
  const rememberedAsTerminal = useOpenedAsTerminal(target);
  const openedAsTerminal = session.mode === "terminal" || rememberedAsTerminal;
  const structuredSupported =
    supportsStructuredSession(session, registrySession, paired) &&
    !(ownsTerminal && openedAsTerminal);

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
  });

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [draft, setDraft] = useSessionDraft(scope, workspaceId, target);
  const { files, setFiles, composer: fileProps } = useChatFiles(scope, workspaceId, target);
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

  const leave = () => {
    clearWorkspacePrompt(target);
    leaveWorkspaceSession(scope, workspaceId);
  };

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
  const editorFolder = agent && !paired && !remote && viewFocused ? folder : undefined;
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
    if (!hosted && (!sideShown || overviewOpen)) {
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
  }, [editorFolder, hosted, overviewOpen, panelActions, sideShown]);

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
    deviceControl,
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

  const header = agent ? (
    <ChannelHeader
      name={name}
      navigation={tabs}
      actionsLabel="Workspace tools"
      actions={headerActions}
    />
  ) : (
    <FramedBar
      aria-label="Session"
      start={
        <>
          <IconButton label="Back to workspace" onClick={leave}>
            <ArrowLeft />
          </IconButton>
          <Text size="control" weight="semibold" className="min-w-0">
            {session.title || "Terminal"}
          </Text>
        </>
      }
    >
      <IconButton
        label={chatToolInfo.activity.name}
        aria-pressed={overviewOpen}
        onClick={() => useSidePanel.getState().toggleActivity()}
      >
        <chatToolInfo.activity.icon />
      </IconButton>
      {!hosted && (!sideShown || overviewOpen) && (
        <IconButton
          label="Toolkit"
          aria-pressed={false}
          onClick={() => useSidePanel.getState().togglePanel()}
        >
          <Wrench />
        </IconButton>
      )}
    </FramedBar>
  );

  return (
    <AgentWorkspaceFrame
      agent={profile}
      messages={structured.conversation?.messages}
      conversationId={effectiveConversationId}
      channelId={effectiveConversationId}
      channelName={registrySession?.agentName || name}
      workingFolder={folder}
      tools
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
              <div className="flex w-full flex-1 flex-col gap-4">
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
                      }}
                    />
                  </TurnAnswersContext.Provider>
                </ProjectFolder>
              </div>
            </div>
            <ComposerDock>
              <AgentTypingLine
                conversation={structured.conversation}
                agent={profile}
                working={structured.working}
              />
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
              <MistyComposer
                value={draft}
                onChange={setDraft}
                {...fileProps}
                onError={(message) => notify({ tone: "error", message })}
                textareaRef={textareaRef}
                onKeyDown={slashMenu.onKeyDown}
                popup={slashMenu.popup}
                onSubmit={submitDraft}
                onQueue={structured.working ? submitDraft : undefined}
                submitLabel={structured.working ? "Queue" : undefined}
                busy={sendingPending && !structured.working}
                sendBlocked={!deviceReadiness.canSend}
                items={composerItems}
                end={
                  <>
                    {deviceControl}
                    {structured.working ? (
                      <IconButton label="Stop run" onClick={() => void structured.stop()}>
                        <Square />
                      </IconButton>
                    ) : null}
                    <DraftDictation
                      textarea={textareaRef}
                      setDraft={setDraft}
                      reportError={(message) => notify({ tone: "error", message })}
                    />
                  </>
                }
                placeholder={
                  structured.working
                    ? `Queue a follow-up for ${agentLabel}…`
                    : `Message ${agentLabel} in ${name}…`
                }
              />
            </ComposerDock>
          </>
        ) : ownsTerminal ? (
          <TerminalAgentPane
            name={agentLabel}
            target={target}
            terminal={terminal}
            prompt={pendingPrompt}
            onDone={dismissPrompt}
          />
        ) : (
          <div className="grid flex-1 place-items-center">
            <Text tone="muted" wrap>
              This session is available in Toolkit → Terminal.
            </Text>
          </div>
        )}
      </div>
    </AgentWorkspaceFrame>
  );
}
