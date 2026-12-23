import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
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
  DraftDictation,
  MistyComposer,
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
} from "@/features/agents";
import { ToolHostContext } from "@/features/agents/tool_host";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import { AgentAvatar } from "@/features/agents";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentTypingLine,
  AgentConversationTranscript,
  TurnAnswersContext,
  type TurnAnswers,
} from "@/features/agents/transcript";
import { useFavoriteEditor } from "@/features/agents/project_repository";
import {
  spaceWindow,
  useWorkspaceViewFocused,
  useWorkspaceViewShown,
} from "@/features/app-windows";
import { parseRemoteFolder } from "@/shared/lib/remote_folder";
import { useSessionDraft } from "./use_session_draft";
import { useWorkspaceConversation } from "./use_workspace_conversation";
import { parsePairedTarget } from "./execution_host_terminal";
import { moveSavedConversation } from "./session_saving";
import { useSlashCommandMenu } from "@/features/agents/composer_controls";
import { takeWaitingDraft, useWaitingDraft } from "./work_draft";
import { useWorkComposerControls } from "./WorkComposerControls";
import { workspaceAgentProfile } from "./workspace_agent_profile";
import { PendingPromptBar } from "./PendingPromptBar";
import { useTranscriptScroll } from "./use_transcript_scroll";
import { useWorkspaceStructuredSession } from "./use_workspace_structured_session";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";
import { localPlatformInfo, supportsStructuredSession } from "./workspace_session_support";
import { WorkspacePromptQueue } from "./WorkspacePromptQueue";
import {
  canAutoSendWorkspacePrompt,
  claimWorkspacePrompt,
  clearWorkspacePrompt,
  leaveWorkspaceSession,
  readWorkspacePrompt,
  restoreWorkspacePrompt,
  type WorkspaceSession,
} from "./workspace_session_view";

/** One running agent or terminal, rendering structured agent transcripts with Misty's composer and tools. */
export function WorkspaceSessionView({
  tabs,
  scope,
  account,
  spaceId,
  personalSpace = true,
  workspaceId,
  name,
  folder,
  session,
  overview,
}: {
  tabs: ReactNode;
  scope: string;
  account?: string;
  spaceId?: string;
  personalSpace?: boolean;
  workspaceId: string;
  name: string;
  folder?: string;
  session: WorkspaceSession;
  overview?: ReactNode;
}) {
  const { kind, target } = session;
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  // The Editor draws the tools as its own blocks, so its chat offers no Toolkit.
  const hosted = useContext(ToolHostContext) !== null;
  const viewShown = useWorkspaceViewShown();
  const viewerUserId = account || "local";
  const { registrySession, elsewhere, fallbackConversationId, effectiveConversationId } =
    useWorkspaceConversation(workspaceId, target, viewerUserId);
  const agent = kind === "agent";
  const paired = parsePairedTarget(target);
  const remote = Boolean(parseRemoteFolder(folder));
  const structuredSupported = supportsStructuredSession(session, registrySession, paired);
  const inChat = structuredSupported;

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
    savedIn: elsewhere ? "server" : structuredSupported ? "here" : "nowhere",
  });

  const OverviewIcon = chatToolInfo.activity.icon;

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [draft, setDraft] = useSessionDraft(scope, workspaceId, target);
  const waitingDraft = useWaitingDraft(scope, workspaceId);
  useLayoutEffect(() => {
    if (waitingDraft === undefined || !viewShown || !structuredSupported || elsewhere) return;
    const text = takeWaitingDraft(scope, workspaceId);
    if (!text) return;
    setDraft((before) => (before.trim() ? `${before}\n\n${text}` : text));
    requestAnimationFrame(() => textareaRef.current?.focus());
  }, [elsewhere, scope, setDraft, structuredSupported, viewShown, waitingDraft, workspaceId]);
  const slashMenu = useSlashCommandMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    engine,
    folder: folder ?? "",
    // The commands listed here are this computer's own.
    disabled: !structuredSupported || remote,
  });
  const [, refreshPrompt] = useState(0);
  const pendingPrompt = readWorkspacePrompt(target);
  const [sendingPending, setSendingPending] = useState(false);

  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: inChat,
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

  const deliverPrompt = useCallback(
    async (text: string, automatic: boolean, fromComposer = false) => {
      if (!structuredSupported || elsewhere) return;
      if (automatic) setSendingPending(true);
      if (fromComposer) setDraft("");
      refreshPrompt((n) => n + 1);
      try {
        const result = await structured.sendPrompt(text);
        if (!result.ok && result.error) {
          if (automatic) restoreWorkspacePrompt(target, text);
          if (fromComposer) {
            setDraft((current) => current || text);
          }
          notify({ tone: "error", message: result.error });
          return;
        }
        clearWorkspacePrompt(target);
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        if (automatic) restoreWorkspacePrompt(target, text);
        if (fromComposer) {
          setDraft((current) => current || text);
        }
        notify({ tone: "error", message });
      } finally {
        if (automatic) setSendingPending(false);
        refreshPrompt((n) => n + 1);
      }
    },
    [elsewhere, setDraft, structured, structuredSupported, target],
  );

  // One-shot dispatch of a staged prompt from WorkspaceAgentChat through the native structured engine runner.
  useEffect(() => {
    if (!structuredSupported || !pendingPrompt || sendingPending) return;
    if (!canAutoSendWorkspacePrompt(target)) return;
    const claimed = claimWorkspacePrompt(target);
    if (claimed) void deliverPrompt(claimed, true);
  }, [deliverPrompt, pendingPrompt, sendingPending, structuredSupported, target]);

  function sendPendingPrompt() {
    if (!pendingPrompt || sendingPending || !structuredSupported) return;
    const claimed = claimWorkspacePrompt(target) ?? pendingPrompt;
    void deliverPrompt(claimed, true);
  }

  function submitDraft() {
    const trimmed = draft.trim();
    if (!trimmed || !structuredSupported) return;
    void deliverPrompt(trimmed, false, true);
  }

  function dismissPrompt() {
    clearWorkspacePrompt(target);
    refreshPrompt((n) => n + 1);
  }

  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => !elsewhere,
      answer: (runId, requestId, decision) => structured.answerApproval(runId, requestId, decision),
      notesInComposer: false,
      ...structured.questions,
    }),
    [elsewhere, structured],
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
  }, [editorFolder, hosted, overviewOpen, sideShown]);

  const localDevice = useMemo(() => localPlatformInfo(), []);
  const { items: composerItems, deviceControl } = useWorkComposerControls({
    account: account ?? "",
    scope,
    conversationId: effectiveConversationId,
    engine: session.provider || profile.engine || undefined,
    localDevice,
    folder,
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
        <OverviewIcon />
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
      reviewOwner={spaceId && account ? { account, spaceId, personal: personalSpace } : undefined}
      header={header}
      overview={overview}
    >
      {editor.dialog}
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]">
        {inChat ? (
          <>
            <div
              ref={transcriptRef}
              data-slot="workspace-agent-chat-stream"
              onScroll={showEarlier}
              className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
            >
              <div className="flex w-full flex-1 flex-col gap-4">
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
                      onRetry: (retryPrompt) => void deliverPrompt(retryPrompt, false),
                    }}
                  />
                </TurnAnswersContext.Provider>
              </div>
            </div>
            <ComposerDock>
              <AgentTypingLine
                conversation={structured.conversation}
                agent={profile}
                working={structured.working}
              />
              {elsewhere ? (
                <Text
                  role="status"
                  size="caption"
                  tone="muted"
                  wrap
                  className="px-4 py-3 text-center"
                >
                  This conversation runs on {elsewhere}. You can read it here.
                </Text>
              ) : null}
              {structuredSupported && !elsewhere && pendingPrompt ? (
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
              {elsewhere ? null : (
                <MistyComposer
                  value={draft}
                  onChange={setDraft}
                  textareaRef={textareaRef}
                  onKeyDown={slashMenu.onKeyDown}
                  popup={slashMenu.popup}
                  onSubmit={submitDraft}
                  onQueue={structured.working ? submitDraft : undefined}
                  submitLabel={structured.working ? "Queue" : undefined}
                  busy={sendingPending && !structured.working}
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
              )}
            </ComposerDock>
          </>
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
