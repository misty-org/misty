import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Archive, Hammer, Sparkles, SquareSlash } from "lucide-react";
import { useNavigate } from "react-router-dom";
import {
  Button,
  ChannelWelcome,
  ComposerDock,
  EmptyState,
  ErrorState,
  PaneLoading,
  composerScrollClass,
  type ActionBarItem,
} from "@misty/ui";
import { AgentAvatar, WorkspaceToolsContext, type TerminalAgentId } from "@/features/agents";
import { useComposerChoices, useSlashCommandMenu } from "@/features/agents/composer_controls";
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
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import type { Space } from "@/features/spaces";
import { PublishRepositoryNow, usePublishableBranch } from "@/features/spaces/space_screens";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import {
  buildThreadPath,
  createBuildThread,
  rememberBuildThreadVisit,
  restoreBuildThread,
  updateBuildThread,
  useBuildThread,
  type BuildThread,
} from "./build_threads";
import {
  BuildAgentReadinessBanner,
  buildPlaceSegments,
  useBuildComposerExtras,
} from "./BuildComposerControls";
import { canInitializeGit, initializeGit } from "./git_setup";
import {
  updateLocalRepository,
  usePlacedFolder,
  useRepositoryRegistry,
} from "./repository_registry";
import { ScriptTrustDialog } from "./ScriptTrustDialog";
import { useBuildThreadHeader } from "./BuildThreadHeader";
import { useBuildThreadSender } from "./use_build_thread_send";
import { useBuildThreadTools } from "./use_build_thread_tools";
import { useWatchedCheckout } from "./workspaces/files/watch_checkout";
import { useChatFiles, wordsFor } from "./workspaces/chat_files";
import { ChatQuestions } from "./workspaces/ChatQuestions";
import { KillTerminalDialog } from "./workspaces/KillTerminalDialog";
import { replyInChat, useChatReply } from "./workspaces/use_chat_reply";
import { ThreadComposer } from "./workspaces/ThreadComposer";
import { useHostSession } from "./workspaces/use_host_session";
import { useSessionDraft } from "./workspaces/use_session_draft";
import { useTranscriptScroll } from "./workspaces/use_transcript_scroll";
import { useWorkspaceAgentLauncher } from "./workspaces/use_workspace_agent_launcher";
import { useWorkspaceStructuredSession } from "./workspaces/use_workspace_structured_session";
import { useWorkComposerControls } from "./workspaces/WorkComposerControls";
import { workspaceAgentProfile } from "./workspaces/workspace_agent_profile";
import { useVerifiedFolder } from "./workspaces/workspace_folder";
import { localPlatformInfo } from "./workspaces/workspace_session_support";
import { WorkspacePromptQueue } from "./workspaces/WorkspacePromptQueue";
import { WorkspaceRecovery } from "./workspaces/WorkspaceRecovery";

export function BuildThreadHome({
  scope,
  threadId,
  account,
  space,
  tabId,
}: {
  scope: string;
  threadId: string;
  account: string;
  space?: Space;
  tabId?: string;
}) {
  const thread = useBuildThread(scope, threadId);
  if (!thread) {
    return (
      <EmptyState
        icon={Hammer}
        title="Thread not found"
        line="Choose a folder or start a new thread from the sidebar."
        explain
      />
    );
  }
  if (thread.archived) {
    return (
      <EmptyState
        icon={Archive}
        title="This thread is archived"
        action={{
          label: "Restore",
          onClick: () => restoreBuildThread(scope, thread.id),
        }}
      />
    );
  }
  return (
    <BuildThreadView
      key={thread.id}
      thread={thread}
      scope={scope}
      account={account}
      space={space}
      tabId={tabId}
    />
  );
}

function BuildThreadView({
  thread,
  scope,
  account,
  space,
  tabId,
}: {
  thread: BuildThread;
  scope: string;
  account: string;
  space?: Space;
  tabId?: string;
}) {
  const repos = useRepositoryRegistry(scope);
  const folderEntry = repos.find((repo) => repo.id === thread.folderId);
  const folderName =
    folderEntry?.name ?? thread.folderPath.split(/[\\/]/).filter(Boolean).pop() ?? "Folder";

  const checkout = usePlacedFolder(scope, thread.checkoutPath);
  const verified = useVerifiedFolder(account, checkout);
  const refreshFolder = verified.refresh;
  useCheckoutUpdates(checkout ?? "", refreshFolder);
  useWatchedCheckout(account, checkout, verified.folder?.path);
  useEffect(() => {
    rememberBuildThreadVisit(scope, thread.id);
  }, [scope, thread.id]);
  useEffect(() => {
    if (!checkout) return;
    window.addEventListener("focus", refreshFolder);
    return () => window.removeEventListener("focus", refreshFolder);
  }, [checkout, refreshFolder]);

  // Git can be set up, or taken away, after the folder was added. The sidebar follows what is there.
  const opened = verified.folder;
  useEffect(() => {
    if (!opened || !folderEntry || opened.path !== folderEntry.path) return;
    if (Boolean(opened.git) !== folderEntry.isGit)
      updateLocalRepository(scope, folderEntry.id, { isGit: Boolean(opened.git) });
  }, [folderEntry, opened, scope]);
  const publishBranch = usePublishableBranch(opened);
  const [publishing, setPublishing] = useState<{ folder: string; branch: string }>();

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const focusComposer = useCallback(() => {
    requestAnimationFrame(() => textareaRef.current?.focus());
  }, []);

  const {
    tools,
    explorer,
    preview,
    killingShell,
    killingShellId,
    setKillingShellId,
    killShell,
    focused,
  } = useBuildThreadTools({
    thread,
    folderName,
    scope,
    account,
    space,
    tabId,
    checkout,
    verified,
    focusComposer,
  });

  const launcher = useWorkspaceAgentLauncher(
    account,
    scope,
    thread.id,
    verified.folder?.path ?? thread.checkoutPath,
    folderName,
    checkout,
  );
  const discoverAgents = launcher.discover;
  useEffect(() => {
    discoverAgents(true);
  }, [discoverAgents]);
  const selectedEngine: TerminalAgentId | undefined =
    thread.engine &&
    (!launcher.options.length || launcher.options.some((opt) => opt.value === thread.engine))
      ? thread.engine
      : undefined;
  const activeOption = launcher.options.find((opt) => opt.value === selectedEngine);
  const activeEngineLabel =
    activeOption?.label ?? (selectedEngine ? engineDisplayName(selectedEngine) : "Agent");

  const viewerUserId = account || "local";
  const profile = useMemo(
    () =>
      workspaceAgentProfile(thread.id, activeEngineLabel, {
        account,
        spaceId: space?.id,
        engine: selectedEngine,
      }),
    [account, activeEngineLabel, selectedEngine, space?.id, thread.id],
  );

  const structured = useWorkspaceStructuredSession({
    conversationId: thread.id,
    workspaceId: thread.id,
    title: thread.title,
    folder: verified.folder?.path ?? checkout,
    spaceId: space?.id,
    viewerUserId,
    viewerName: "You",
    agentProfile: profile,
    agentLabel: activeEngineLabel,
    engine: selectedEngine,
    registrySessionId: thread.id,
    conversationName: thread.title,
    savedIn: thread.started ? "here" : "nowhere",
  });

  const hostSession = useHostSession(viewerUserId, thread.id, thread.id);
  const waitingAgents = useWaitingAgents(hostSession);
  const endedMessage = useChatEnded(hostSession, structured.runs);

  const [draft, setDraft] = useSessionDraft(scope, thread.id, thread.id);
  const { files, setFiles, composer: fileProps } = useChatFiles(scope, thread.id, thread.id);
  const reply = useChatReply([scope, thread.id, thread.id], textareaRef, setDraft);
  const navigate = useNavigate();
  /** Another thread in the same checkout, with the same agent and model, that answers these words. */
  const newThreadFrom = useCallback(
    (quote: string) => {
      const created = createBuildThread(scope, {
        folderId: thread.folderId,
        folderPath: thread.folderPath,
        checkoutPath: thread.checkoutPath,
        worktreeMode: thread.worktreeMode,
        worktreeBranch: thread.worktreeBranch,
        baseBranch: thread.baseBranch,
        engine: selectedEngine,
      });
      const { byConversation, choose } = useComposerChoices.getState();
      const choices = byConversation[thread.id];
      if (choices) choose(account, created.id, choices);
      replyInChat([scope, created.id, created.id], quote);
      navigate(buildThreadPath(created.id));
    },
    [account, navigate, scope, selectedEngine, thread],
  );
  const sender = useBuildThreadSender({
    account,
    scope,
    thread,
    folderName,
    folder: verified.folder,
    selectedEngine,
    hasActiveOption: Boolean(activeOption),
    sendPrompt: structured.sendPrompt,
    setDraft,
    setFiles,
  });

  const remoteFolder = parseRemoteFolder(checkout);
  const slashMenu = useSlashCommandMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    engine: selectedEngine,
    folder: verified.folder?.path ?? "",
    disabled: !selectedEngine || Boolean(remoteFolder),
  });

  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: true,
    conversationId: thread.id,
    conversation: structured.conversation,
    working: structured.working,
    hasOlder: structured.hasOlder,
    loadOlder: structured.loadOlder,
  });

  const submitDraft = () => {
    const words = wordsFor(draft, files);
    // What can't be sent yet stays in the box, with the words it answers.
    if (!words || sender.sending || !activeOption) return;
    const message = reply.takeReply(words);
    void sender.deliverPrompt(message, { draft: reply.quote ? message : draft, files });
  };

  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => true,
      answer: (runId, requestId, decision) => structured.answerApproval(runId, requestId, decision),
      notesInComposer: false,
      ...structured.questions,
    }),
    [structured],
  );

  const editorFolder = !remoteFolder && focused ? (verified.folder?.path ?? checkout) : undefined;
  const branchTopic =
    thread.worktreeBranch ||
    verified.folder?.git?.branch?.replace(/^refs\/heads\//, "") ||
    undefined;
  const { header, dialogs } = useBuildThreadHeader({
    account,
    scope,
    thread,
    folder: verified.folder?.path ?? checkout,
    editorFolder,
    tabId,
  });

  const localDevice = useMemo(() => localPlatformInfo(), []);
  const {
    items: runtimeItems,
    device,
    deviceReadiness,
  } = useWorkComposerControls({
    account,
    scope,
    conversationId: thread.id,
    engine: selectedEngine,
    localDevice,
    folder: verified.folder?.path ?? checkout,
    workspaceId: thread.id,
    disabled: sender.sending,
    includeModel: false,
    showModeLabel: true,
  });

  const { items: buildExtras, openModelPicker } = useBuildComposerExtras({
    account,
    thread,
    checkout: verified.folder?.path ?? checkout,
    engineOptions: launcher.options,
    activeEngine: selectedEngine,
    activeEngineLabel,
    disabled: sender.sending,
    onSelectEngine: (next) => updateBuildThread(scope, thread.id, { engine: next }, false),
  });

  const openSlashMenu = useCallback(() => {
    const field = textareaRef.current;
    const base = field?.value ?? draft;
    const caret = field?.selectionStart ?? base.length;
    const end = field?.selectionEnd ?? caret;
    const before = base.slice(0, caret);
    const prefix = before && !/\s$/.test(before) ? " /" : "/";
    const next = before + prefix + base.slice(end);
    const nextCaret = before.length + prefix.length;
    setDraft(next);
    requestAnimationFrame(() => {
      const target = textareaRef.current;
      if (!target) return;
      target.focus();
      target.setSelectionRange(nextCaret, nextCaret);
    });
  }, [draft, setDraft]);

  const composerItems = useMemo<ActionBarItem[]>(() => {
    const slashItem: ActionBarItem | null =
      selectedEngine && !remoteFolder
        ? {
            id: "commands",
            icon: SquareSlash,
            label: "Commands",
            priority: 3,
            disabled: sender.sending,
            onSelect: openSlashMenu,
          }
        : null;
    return [...runtimeItems, ...(slashItem ? [slashItem] : []), ...buildExtras];
  }, [buildExtras, openSlashMenu, remoteFolder, runtimeItems, selectedEngine, sender.sending]);

  return (
    <WorkspaceToolsContext value={tools}>
      <AgentWorkspaceFrame
        agent={profile}
        messages={structured.conversation?.messages}
        conversationId={thread.id}
        channelId={thread.id}
        channelName={thread.title}
        workingFolder={verified.folder?.path ?? checkout}
        tools
        reviewOwner={
          space?.id && account ? { account, spaceId: space.id, personal: false } : undefined
        }
        header={header}
      >
        {dialogs}
        <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]">
          <div
            ref={transcriptRef}
            data-slot="workspace-agent-chat-stream"
            onScroll={showEarlier}
            className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
          >
            <div className="flex min-h-full w-full shrink-0 flex-col gap-4">
              {verified.error ||
              preview.recovery ||
              (!verified.busy && explorer.unavailable.length > 0) ? (
                <div className="mx-auto w-full max-w-3xl px-4">
                  <WorkspaceRecovery
                    preview={preview.recovery}
                    folderError={verified.error}
                    onRetryFolder={refreshFolder}
                    unsavedElsewhere={!verified.busy && explorer.unavailable.length > 0}
                    onDiscardUnsaved={() => void explorer.discardUnavailable()}
                    terminalsError={false}
                    onRetryTerminals={() => {}}
                  />
                </div>
              ) : null}
              <ProjectFolder value={remoteFolder?.path ?? verified.folder?.path ?? checkout}>
                <TurnAnswersContext.Provider value={turnAnswers}>
                  <AgentConversationTranscript
                    showCreate={false}
                    onCreate={() => {}}
                    onRunPlan={(planPrompt) => void sender.deliverPrompt(planPrompt)}
                    onKeepPlanning={() => {}}
                    emptyContent={
                      structured.loading && thread.started ? (
                        <PaneLoading label="Loading conversation" />
                      ) : structured.problem ? (
                        <ErrorState
                          title="Couldn’t load this thread"
                          line="Check your connection, then try again."
                          action={{ label: "Try again", onClick: structured.reload }}
                        />
                      ) : (
                        <div className="px-4">
                          <ChannelWelcome
                            mark={
                              selectedEngine ? (
                                <AgentAvatar agent={profile} size="lg" />
                              ) : (
                                <span className="flex size-12 items-center justify-center rounded-xl bg-row-hover text-cream-muted">
                                  <Hammer className="size-6" aria-hidden="true" />
                                </span>
                              )
                            }
                            title={folderName}
                            line={
                              selectedEngine
                                ? branchTopic
                                  ? `Ready on ${branchTopic}. Ask ${activeEngineLabel} to build, fix, or explain anything here.`
                                  : `Ask ${activeEngineLabel} to build, fix, or explain anything in this folder.`
                                : branchTopic
                                  ? `Ready on ${branchTopic}. Choose a model to start building here.`
                                  : "Choose a model to start building in this folder."
                            }
                          />
                          {!selectedEngine && launcher.options.length > 0 ? (
                            <div className="mt-3 flex justify-center">
                              <Button variant="secondary" icon={Sparkles} onClick={openModelPicker}>
                                Choose model
                              </Button>
                            </div>
                          ) : null}
                        </div>
                      )
                    }
                    view={{
                      personal: true,
                      conversation: structured.conversation,
                      agent: profile,
                      working: structured.working,
                      onRetry: (prompt) => void sender.deliverPrompt(prompt),
                      onReply: reply.onReply,
                      onEdit: reply.onEdit,
                      onNewThread: newThreadFrom,
                      waitingAgents,
                    }}
                  />
                </TurnAnswersContext.Provider>
              </ProjectFolder>
            </div>
          </div>

          <ComposerDock column>
            <ChatEndedNote message={endedMessage} />
            <ChatQuestions conversationId={thread.id} name={profile.name} />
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
              engine={selectedEngine}
              engineLabel={activeEngineLabel}
              hasInstalledAgents={launcher.options.length > 0}
              loading={Boolean(launcher.loading)}
              elsewhere={launcher.elsewhere}
              onRecheck={() => launcher.discover(true)}
            />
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
              busy={sender.sending && !structured.working}
              sendBlocked={
                !activeOption || !deviceReadiness.canSend || (!verified.folder && !checkout)
              }
              items={composerItems}
              path={[
                device,
                ...buildPlaceSegments({
                  thread,
                  folder: verified.folder,
                  folderName,
                  disabled: sender.sending,
                  onSelectMode: (next) =>
                    updateBuildThread(scope, thread.id, { worktreeMode: next }, false),
                  onInitializeGit:
                    opened && canInitializeGit(opened.path)
                      ? () => void initializeGit(account, opened.path)
                      : undefined,
                  onPublish:
                    opened && publishBranch && space?.id
                      ? () => setPublishing({ folder: opened.path, branch: publishBranch })
                      : undefined,
                }),
              ]}
              attachedChips={reply.chip}
              usage={{
                conversationId: thread.id,
                engine: selectedEngine,
                hostId: launcher.elsewhere?.hostId,
              }}
              placeholder={selectedEngine ? "Ask anything…" : "Choose a model to start…"}
            />
          </ComposerDock>
        </div>
      </AgentWorkspaceFrame>
      {publishing && space?.id ? (
        <PublishRepositoryNow
          account={account}
          spaceId={space.id}
          folder={publishing.folder}
          branch={publishing.branch}
          onClose={() => setPublishing(undefined)}
        />
      ) : null}
      <KillTerminalDialog
        title={killingShell?.title}
        open={!!killingShell}
        onClose={() => setKillingShellId(null)}
        onKill={async () => {
          if (killingShellId) await killShell(killingShellId);
        }}
      />
      <ScriptTrustDialog
        prompt={sender.pendingHook}
        busy={sender.runningHook}
        onCancel={sender.dismissPendingHook}
        onTrustAndRun={sender.trustAndRunPendingHook}
      />
    </WorkspaceToolsContext>
  );
}
