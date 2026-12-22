import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  ArrowLeft,
  Copy,
  Send,
  Square,
  SquareArrowOutUpRight,
  Wrench,
  X,
} from "lucide-react";
import {
  Button,
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  FramedBar,
  IconButton,
  Text,
  devicePlatform,
  notify,
  type ActionBarItem,
} from "@misty/ui";
import {
  AgentWorkspaceFrame,
  DraftDictation,
  MistyComposer,
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
} from "@/features/agents";
import { AgentAvatar } from "@/features/agents/personal/AgentPicture";
import { engineDisplayName } from "@/features/agents/personal/engine_display_name";
import { AgentTypingLine } from "@/features/agents/conversations/view/AgentTypingLine";
import { AgentConversationTranscript } from "@/features/agents/conversations/view/AgentConversationTranscript";
import { TurnAnswersContext, type TurnAnswers } from "@/features/agents/turns/turn_answers";
import { useFavoriteEditor } from "@/features/agents/project_repository";
import { spaceWindow, useWorkspaceViewFocused } from "@/features/app-windows";
import { useSessionRegistry, type AgentSession } from "@/features/sessions";
import { parsePairedTarget } from "./execution_host_terminal";
import { useSlashCommandMenu } from "@/features/agents/conversations/composer/controls/use_slash_command_menu";
import { useWorkComposerControls } from "./use_work_composer_controls";
import { workspaceAgentProfile, workspaceChatId } from "./workspace_agent_profile";
import {
  useWorkspaceStructuredSession,
  useWorkspaceStructuredSessionStore,
} from "./use_workspace_structured_session";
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

function localPlatformInfo(): { platform: ReturnType<typeof devicePlatform>; label: string } {
  const raw =
    typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "";
  const lower = raw.toLowerCase();
  if (lower.includes("mac")) return { platform: devicePlatform("macos"), label: "Mac" };
  if (lower.includes("win")) return { platform: devicePlatform("windows"), label: "Windows" };
  return { platform: devicePlatform("linux"), label: "Linux" };
}

function supportsStructuredSession(
  session: WorkspaceSession,
  registrySession: AgentSession | undefined,
  paired: ReturnType<typeof parsePairedTarget>,
): boolean {
  if (session.kind !== "agent") return false;
  if (paired) return false;
  if (session.target.startsWith("bridge-") || session.target.startsWith("cloud:")) return false;
  if (
    session.mode === "terminal" &&
    registrySession &&
    registrySession.bindings.length > 0 &&
    registrySession.bindings.every((b) => b.kind === "herdr_pty") &&
    !registrySession.provider
  ) {
    return false;
  }
  return true;
}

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
  const registrySession = useSessionRegistry((s) => s.findByRuntimeId(target));
  const agent = kind === "agent";
  const paired = parsePairedTarget(target);
  const structuredSupported = supportsStructuredSession(session, registrySession, paired);
  const inChat = structuredSupported;

  const viewerUserId = account || "local";
  const agentLabel = engineDisplayName(registrySession?.agentName || session.title || "Agent");
  const engine = registrySession?.provider || session.provider || undefined;

  const profile = useMemo(
    () =>
      workspaceAgentProfile(workspaceId, agentLabel, {
        account,
        engine,
        spaceId: registrySession?.linkedSpaceId || spaceId || undefined,
      }),
    [
      account,
      engine,
      name,
      agentLabel,
      registrySession?.linkedSpaceId,
      session.title,
      spaceId,
      workspaceId,
    ],
  );

  const fallbackConversationId = target
    ? `${workspaceChatId(workspaceId)}:${target}`
    : workspaceChatId(workspaceId);
  const effectiveConversationId = registrySession?.sessionId ?? fallbackConversationId;

  useEffect(() => {
    if (registrySession?.sessionId && registrySession.sessionId !== fallbackConversationId) {
      useWorkspaceStructuredSessionStore
        .getState()
        .adoptConversation(fallbackConversationId, registrySession.sessionId);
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
  });

  const OverviewIcon = chatToolInfo.activity.icon;

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const transcriptRef = useRef<HTMLDivElement | null>(null);
  const [draft, setDraft] = useState("");
  const slashMenu = useSlashCommandMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    engine,
    folder: folder ?? "",
    disabled: !structuredSupported,
  });
  const [, refreshPrompt] = useState(0);
  const pendingPrompt = readWorkspacePrompt(target);
  const [sendingPending, setSendingPending] = useState(false);

  useLayoutEffect(() => {
    if (inChat && transcriptRef.current) {
      transcriptRef.current.scrollTop = transcriptRef.current.scrollHeight;
    }
  }, [inChat, structured.conversation?.messages.length, structured.working]);

  const leave = () => {
    clearWorkspacePrompt(target);
    leaveWorkspaceSession(scope, workspaceId);
  };

  const deliverPrompt = useCallback(
    async (text: string, automatic: boolean, fromComposer = false) => {
      if (!structuredSupported) return;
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
    [structured, structuredSupported, target],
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

  async function copyPrompt() {
    if (!pendingPrompt) return;
    try {
      await navigator.clipboard.writeText(pendingPrompt);
      notify({ message: "Copied prompt." });
    } catch {
      notify({ tone: "error", message: "Couldn’t copy this prompt." });
    }
  }

  function dismissPrompt() {
    clearWorkspacePrompt(target);
    refreshPrompt((n) => n + 1);
  }

  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => true,
      answer: (runId, requestId, decision) => structured.answerApproval(runId, requestId, decision),
      notesInComposer: false,
    }),
    [structured],
  );

  // Only the workspace on screen may open its folder, so a hidden tab never answers the shortcut.
  const viewFocused = useWorkspaceViewFocused();
  const editorFolder = agent && !paired && viewFocused ? folder : undefined;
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
  }, [editorFolder, overviewOpen, sideShown]);

  const localDevice = useMemo(() => localPlatformInfo(), []);
  const { items: composerItems, deviceControl } = useWorkComposerControls({
    account: account ?? "",
    scope,
    conversationId: effectiveConversationId,
    engine: session.provider || profile.engine || undefined,
    localDevice,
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
      {(!sideShown || overviewOpen) && (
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

  const pendingBar =
    structuredSupported && pendingPrompt ? (
      <FramedBar
        size="tools"
        aria-label="Pending prompt"
        start={
          <Text size="meta" tone="muted" className="min-w-0">
            {pendingPrompt}
          </Text>
        }
      >
        <Button
          size="sm"
          variant="primary"
          icon={Send}
          disabled={sendingPending}
          onClick={sendPendingPrompt}
        >
          Send
        </Button>
        <IconButton label="Copy prompt" onClick={() => void copyPrompt()}>
          <Copy />
        </IconButton>
        <IconButton label="Dismiss prompt" onClick={dismissPrompt}>
          <X />
        </IconButton>
      </FramedBar>
    ) : null;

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
                      !pendingPrompt ? (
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
              {pendingBar}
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
