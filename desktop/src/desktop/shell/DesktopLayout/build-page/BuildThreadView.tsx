import { useCallback, useMemo, useRef } from "react";
import { Archive, Hammer } from "lucide-react";
import { ComposerDock, EmptyState, composerScrollClass } from "@misty-ui/desktop";
import { WorkspaceToolsContext } from "@/features/agents";
import { useChatEnded, useWaitingAgents, ChatForkDialog } from "@/features/agents/transcript";
import { AgentWorkspaceFrame } from "@/features/agents/workScreens";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { ChatFind, buildThreadFindKey } from "@/features/chat-find";
import type { Space } from "@/features/spaces";
import { parseRemoteFolder } from "@misty/work/project/remoteFolder";
import {
  restoreBuildThread,
  updateBuildThread,
  useBuildThread,
  type BuildThread,
} from "./buildThreads";
import { AgentRoutingProvider } from "@/features/agents/routing";
import { useLocalUsageSnapshots } from "@/desktop/shell/DesktopLayout/bottom-bar/StatusUsage";
import { useSwarmCommand } from "./swarm/useSwarmCommand";
import { ChatNote } from "./list/ChatNote";
import { useChatCommands } from "./composer/useChatCommands";
import { ScriptTrustDialog } from "./ScriptTrustDialog";
import { BuildThreadComposer } from "./BuildThreadComposer";
import { useBuildThreadHeader } from "./BuildThreadHeader";
import { useBuildThreadSender } from "./useBuildThreadSend";
import { useBuildThreadTools } from "./useBuildThreadTools";
import { useChatFiles } from "./workspaces/chatFiles";
import { KillTerminalDialog } from "./workspaces/KillTerminalDialog";
import { useChatReply, useTurnMessageActions } from "./workspaces/UseChatReply";
import { useHostSession } from "./workspaces/useHostSession";
import { useSetSessionDraft } from "./workspaces/useSessionDraft";
import { useTranscriptScroll } from "./workspaces/useTranscriptScroll";
import { localPlatformInfo } from "./workspaces/workspaceSessionSupport";
import { WorkspaceRecovery } from "./workspaces/WorkspaceRecovery";
import { useThreadCheckout } from "./useThreadCheckout";
import { useThreadAgent } from "./useThreadAgent";
import { useThreadFork } from "./useThreadFork";
import { useBuildChatSharing } from "./useBuildChatSharing";
import { BuildChatShareBanner } from "./BuildChatShareBanner";
import { BuildThreadDockNotices } from "./BuildThreadDockNotices";
import { useBuildThreadPlace } from "./UseBuildThreadPlace";
import { useThreadConversation } from "./useThreadConversation";
import { useThreadComposerControls } from "./useThreadComposerControls";
import { BuildThreadTranscript } from "./BuildThreadTranscript";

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
  const { repos, folderEntry, folderName, checkout, verified, refreshFolder, existingWorktrees } =
    useThreadCheckout(account, scope, thread);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const chatRootRef = useRef<HTMLDivElement>(null);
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

  const { launcher, selectedEngine, activeOption, activeEngineLabel, viewerUserId, profile } =
    useThreadAgent({
      account,
      scope,
      thread,
      checkout,
      folder: verified.folder?.path,
      spaceId: space?.id,
    });

  const currentDeviceId = useCurrentDeviceId();
  const { threadHostState, offlineReadOnly, structured, older } = useThreadConversation({
    scope,
    thread,
    viewerUserId,
    profile,
    engine: selectedEngine,
    engineLabel: activeEngineLabel,
    folder: verified.folder?.path ?? checkout,
    spaceId: space?.id,
  });

  const hostSession = useHostSession(viewerUserId, thread.id, thread.id);
  const waitingAgents = useWaitingAgents(hostSession);
  const endedMessage = useChatEnded(hostSession, structured.runs);

  const setDraft = useSetSessionDraft(scope, thread.id, thread.id);
  const { snapshots: localUsageSnapshots } = useLocalUsageSnapshots();
  const { files, setFiles, composer: fileProps } = useChatFiles(scope, thread.id, thread.id);
  const reply = useChatReply([scope, thread.id, thread.id], textareaRef, setDraft);
  const localDevice = useMemo(() => localPlatformInfo(), []);
  const { forkMessage, setForkMessage, forkHosts, handleForkSubmit, newThreadFrom } = useThreadFork(
    {
      account,
      scope,
      thread,
      selectedEngine,
      runs: structured.runs,
      folder: verified.folder,
      checkout,
      repos,
      localDeviceLabel: localDevice.label,
    },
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

  const { deliverPrompt } = sender;
  /** The same between renders, so the messages aren't drawn again with everything else. */
  const askAgain = useCallback((prompt: string) => void deliverPrompt(prompt), [deliverPrompt]);

  const remoteFolder = parseRemoteFolder(checkout);
  const turnMessageActions = useTurnMessageActions({
    account: viewerUserId,
    conversationId: thread.id,
    workspaceId: thread.id,
    folder: verified.folder?.path ?? checkout,
    runs: structured.runs,
    sendPrompt: (text) => sender.deliverPrompt(text),
    truncateDisabled: Boolean(remoteFolder),
  });
  const editorFolder = !remoteFolder && focused ? (verified.folder?.path ?? checkout) : undefined;
  const { header, dialogs, openDialog, openShare, folderActions } = useBuildThreadHeader({
    account,
    scope,
    thread,
    folder: verified.folder?.path ?? checkout,
    editorFolder,
    tabId,
  });
  const openSwarm = useSwarmCommand(thread);
  const chatCommands = useChatCommands({
    scope,
    thread,
    engine: selectedEngine,
    hostId: launcher.elsewhere?.hostId,
    messages: structured.conversation?.messages,
    working: structured.working,
    canSend: Boolean(activeOption) && !offlineReadOnly,
    setDraft,
    send: (text) => void sender.deliverPrompt(text),
    stop: () => void structured.stop(),
    openDialog,
    openSwarm,
  });
  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: true,
    conversationId: thread.id,
    conversation: structured.conversation,
    working: structured.working,
    hasOlder: structured.hasOlder,
    loadOlder: structured.loadOlder,
  });

  const branchTopic =
    thread.worktreeBranch ||
    verified.folder?.git?.branch?.replace(/^refs\/heads\//, "") ||
    undefined;
  const sharing = useBuildChatSharing(account, thread, currentDeviceId);

  const { composerItems, device, deviceReadiness, openModelPicker } = useThreadComposerControls({
    account,
    scope,
    thread,
    folder: verified.folder?.path ?? checkout,
    engine: selectedEngine,
    engineLabel: activeEngineLabel,
    engineOptions: launcher.options,
    localDevice,
    disabled: sender.sending,
    asksForModel: focused && !offlineReadOnly,
  });

  const { place, publishDialog } = useBuildThreadPlace({
    account,
    scope,
    thread,
    spaceId: space?.id,
    folder: verified.folder,
    folderName,
    disabled: sender.sending,
    existingWorktrees,
    onPullRequest: () => openDialog("pull"),
    folderActions,
  });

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
        <AgentRoutingProvider
          account={account}
          conversationId={thread.id}
          engine={selectedEngine}
          engineLabel={activeEngineLabel}
          hostId={launcher.elsewhere?.hostId}
          hostOnline={deviceReadiness.canSend}
          working={structured.working}
          runs={structured.runs}
          engineOptions={launcher.options}
          usageSnapshots={launcher.elsewhere ? undefined : localUsageSnapshots}
          onSelectEngine={(next) => updateBuildThread(scope, thread.id, { engine: next }, false)}
          onOpenModelPicker={openModelPicker}
          onSendPrompt={(prompt, override) =>
            override?.engine
              ? structured.sendPrompt(prompt, undefined, { engine: override.engine })
              : sender.deliverPrompt(prompt)
          }
        >
          <div
            ref={chatRootRef}
            className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]"
          >
            <ChatFind
              findKey={buildThreadFindKey(thread.id)}
              rootRef={chatRootRef}
              active={focused}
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
                <BuildChatShareBanner
                  sharing={sharing}
                  viewerUserId={viewerUserId}
                  onManage={openShare}
                />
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
                <div className="mx-auto w-full max-w-3xl px-4">
                  <ChatNote scope={scope} thread={thread} />
                </div>
                <BuildThreadTranscript
                  thread={thread}
                  folder={remoteFolder?.path ?? verified.folder?.path ?? checkout}
                  folderName={folderName}
                  branch={branchTopic}
                  engine={selectedEngine}
                  engineLabel={activeEngineLabel}
                  profile={profile}
                  structured={structured}
                  turnActions={turnMessageActions}
                  setDraft={setDraft}
                  onDraftAdded={focusComposer}
                  view={{
                    onRetry: askAgain,
                    onReply: reply.onReply,
                    onEdit: reply.onEdit,
                    onNewThread: newThreadFrom,
                    onFork: setForkMessage,
                    waitingAgents,
                    older,
                  }}
                />
              </div>
            </div>

            <ComposerDock column>
              <BuildThreadDockNotices
                account={account}
                scope={scope}
                thread={thread}
                folder={verified.folder?.path ?? checkout}
                spaceId={space?.id}
                structured={structured}
                sender={sender}
                launcher={launcher}
                engine={selectedEngine}
                engineLabel={activeEngineLabel}
                profile={profile}
                canAct={deviceReadiness.canSend}
                endedMessage={endedMessage}
                typing={
                  sharing.workers.length
                    ? sharing.together?.people
                        .filter((person) => person.typing)
                        .map(({ name }) => name)
                    : undefined
                }
                onOpenModelPicker={openModelPicker}
              />
              <BuildThreadComposer
                scope={scope}
                threadId={thread.id}
                spaceId={space?.id}
                folder={verified.folder?.path ?? checkout}
                hostId={remoteFolder?.hostId}
                elsewhere={Boolean(remoteFolder || launcher.elsewhere || threadHostState.isRemote)}
                engine={selectedEngine}
                canAsk={Boolean(activeOption)}
                commands={chatCommands}
                reply={reply}
                files={files}
                sending={sender.sending}
                deliverPrompt={sender.deliverPrompt}
                {...fileProps}
                textareaRef={textareaRef}
                working={structured.working}
                onStop={() => void structured.stop()}
                busy={sender.sending && !structured.working}
                sendBlocked={
                  offlineReadOnly ||
                  !activeOption ||
                  !deviceReadiness.canSend ||
                  (!verified.folder && !checkout)
                }
                items={composerItems}
                path={[device, ...place]}
                usage={{
                  conversationId: thread.id,
                  engine: selectedEngine,
                  hostId: launcher.elsewhere?.hostId,
                }}
                placeholder={
                  offlineReadOnly
                    ? `${threadHostState.hostDeviceName ?? "This computer"} is offline — reading last synced copy`
                    : selectedEngine
                      ? "Ask anything…"
                      : "Choose a model to start…"
                }
              />
            </ComposerDock>
          </div>
        </AgentRoutingProvider>
      </AgentWorkspaceFrame>
      {publishDialog}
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
      <ChatForkDialog
        open={Boolean(forkMessage)}
        onOpenChange={(next) => {
          if (!next) setForkMessage(null);
        }}
        sourceConversationId={thread.id}
        sourceTitle={thread.title}
        sourceEngine={selectedEngine}
        sourceFolder={verified.folder?.path ?? checkout ?? thread.checkoutPath}
        sourceFolderId={thread.folderId}
        sourceRepoPath={thread.folderPath}
        sourceRepoName={folderName}
        sourceIsGit={Boolean(verified.folder?.git || folderEntry?.isGit)}
        sourceBranch={branchTopic}
        sourceHostId={remoteFolder?.hostId ?? "local"}
        hosts={forkHosts}
        repositories={repos}
        localEngineOptions={launcher.options}
        onSubmit={handleForkSubmit}
      />
    </WorkspaceToolsContext>
  );
}
