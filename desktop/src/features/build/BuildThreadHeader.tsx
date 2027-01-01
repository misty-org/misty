import { useEffect, useState } from "react";
import { Archive, ListTree, Pencil, Pin, PinOff, Trash2, Users, Wrench } from "lucide-react";
import {
  ChannelHeader,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  notify,
  type ActionBarItem,
} from "@misty-ui/desktop";
import { chatToolInfo, sidePanelShown, useSidePanel } from "@features/agents";
import { useShowAllSteps } from "@features/agents/transcript";
import { ChatRoleChangeDialog } from "@features/agents/role-change";
import { AutobuildDialog } from "@features/agents/workScreens";
import { DebateDialog } from "@features/agents/workScreens";
import { useFavoriteEditor } from "@features/agents/projectRepository";
import { spaceWindow, useWorkspaceViewFocusWatch } from "@app/windows";
import { commentDraftPort } from "@shared/lib/commentDraftPort";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { canShareBuildChat } from "@misty/together/sharedBuildChats";
import { updateBuildThread, useBuildThreads, type BuildThread } from "./buildThreads";
import { toggleBuildThreadPin } from "./buildThreadActions";
import { ShareBuildChatDialog } from "./shared/ShareBuildChatDialog";
import {
  DeleteBuildThreadDialog,
  RenameBuildItemDialog,
  WorktreeBranchNameDialog,
} from "./BuildThreadDialogs";
import { BuildFoldersDialog } from "./BuildFoldersDialog";
import { RepoScriptsDialog } from "./RepoScriptsDialog";
import { PullRequestDialog } from "./review/PullRequestDialog";
import { archiveChats } from "./list/ArchiveChat";
import { CloseSplit } from "./CloseSplit";
import { requestBuildFoldersEdit, requestWorktreeBranchEdit } from "./worktreePrefs";
import { failureText, revealWorktree } from "./worktrees";

/** What a thread can have open over it, one at a time. */
type ThreadDialog =
  | "rename"
  | "delete"
  | "share"
  | "branch"
  | "folders"
  | "scripts"
  | "pull"
  | "role"
  | "autobuild"
  | "debate";

/**
 * A thread's header: its name with a ⋯ of what is about the thread itself, and at the end the icons
 * that open its Overview and Toolkit. What is about its folder or branch is in the line under the
 * message box, and what an agent is asked to do is a `/` command.
 */
export function useBuildThreadHeader({
  account,
  scope,
  thread,
  folder,
  editorFolder,
  tabId,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  /** Where the thread works. */
  folder?: string;
  /** The folder an editor on this computer can open. */
  editorFolder?: string;
  tabId?: string;
}) {
  const sideShown = useSidePanel(sidePanelShown);
  const overviewOpen = useSidePanel((state) => state.activity);

  const focus = useWorkspaceViewFocusWatch();
  const editor = useFavoriteEditor({
    account,
    space: spaceWindow().spaceId,
    scope: editorFolder ? JSON.stringify([scope, thread.id, editorFolder]) : "",
    focus,
    resolve: async () => editorFolder ?? "",
  });

  const { showAllSteps, setShowAllSteps } = useShowAllSteps(thread.id);
  const [dialog, setDialog] = useState<ThreadDialog | null>(null);
  const close = () => setDialog(null);
  const allThreads = useBuildThreads(dialog === "role" ? scope : undefined);
  const mayShareChat =
    Boolean(account && account !== "local") &&
    canShareBuildChat({
      id: thread.id,
      workspaceId: thread.id,
      startedBy: thread.startedBy,
      parentThreadId: thread.parentThreadId,
      archived: thread.archived,
    });
  const sendWorkflowPrompt = (prompt: string, message: string) => {
    const port = commentDraftPort.maybe();
    if (!port) {
      void navigator.clipboard?.writeText(prompt);
      notify({ message: "Workflow prompt copied to clipboard." });
      return;
    }
    void Promise.resolve(port.insertDraft(thread.id, prompt, { navigate: false }))
      .then(() => notify({ message }))
      .catch((error: unknown) => notify({ tone: "error", message: failureText(error) }));
  };
  const local = Boolean(folder) && !parseRemoteFolder(folder);
  const repoDisplayName = thread.folderPath.split(/[\\/]/).filter(Boolean).pop() ?? "repository";

  useEffect(
    () =>
      requestWorktreeBranchEdit.listen((targetId) => {
        if (targetId === thread.id && !thread.started) setDialog("branch");
      }),
    [thread.id, thread.started],
  );
  useEffect(
    () =>
      requestBuildFoldersEdit.listen((targetId) => {
        if (targetId === thread.id) setDialog("folders");
      }),
    [thread.id],
  );
  const showFolder = () => {
    if (!folder) return;
    revealWorktree(account, folder).catch((error: unknown) =>
      notify({ tone: "error", message: failureText(error) }),
    );
  };

  const actions: ActionBarItem[] = [
    {
      id: "activity",
      icon: chatToolInfo.activity.icon,
      label: chatToolInfo.activity.name,
      priority: 4,
      pressed: overviewOpen,
      onSelect: () => useSidePanel.getState().toggleActivity(),
    },
    {
      id: "tools",
      icon: Wrench,
      label: "Toolkit",
      priority: 3,
      pressed: sideShown && !overviewOpen,
      onSelect: () => useSidePanel.getState().togglePanel(),
    },
  ];

  const header = (
    <ChannelHeader
      name={thread.title}
      menu={
        <>
          <MenuItem icon={Pencil} label="Rename" onSelect={() => setDialog("rename")} />
          <MenuItem
            icon={thread.pinned ? PinOff : Pin}
            label={thread.pinned ? "Unpin thread" : "Pin thread"}
            onSelect={() => toggleBuildThreadPin(scope, thread.id)}
          />
          <MenuCheckItem
            icon={ListTree}
            label="Show all steps"
            checked={showAllSteps}
            closeOnSelect
            onCheckedChange={setShowAllSteps}
          />
          {mayShareChat ? (
            <MenuItem icon={Users} label="Share chat…" onSelect={() => setDialog("share")} />
          ) : null}
          <MenuSeparator />
          <MenuItem
            icon={Archive}
            label="Archive"
            onSelect={() => void archiveChats(scope, [thread])}
          />
          <MenuItem icon={Trash2} label="Delete" danger onSelect={() => setDialog("delete")} />
        </>
      }
      actions={actions}
      end={<CloseSplit tabId={tabId} />}
    />
  );

  const dialogs = (
    <>
      {editor.dialog}
      <RenameBuildItemDialog
        open={dialog === "rename"}
        title="Rename thread"
        initialValue={thread.title}
        onClose={close}
        onSave={(title) => updateBuildThread(scope, thread.id, { title, customTitle: true }, false)}
      />
      <DeleteBuildThreadDialog
        account={account}
        scope={scope}
        thread={dialog === "delete" ? thread : null}
        onClose={close}
      />
      <WorktreeBranchNameDialog
        open={dialog === "branch"}
        account={account}
        scope={scope}
        repoName={repoDisplayName}
        repoPath={thread.folderPath}
        initialBranch={thread.worktreeBranch}
        initialBase={thread.baseBranch}
        initialCarryUncommitted={Boolean(thread.carryUncommitted)}
        title="Worktree branch"
        confirmLabel="Save"
        onClose={close}
        onConfirm={({ branch, base, carryUncommitted }) =>
          updateBuildThread(
            scope,
            thread.id,
            {
              worktreeMode: "worktree",
              checkoutPath: thread.folderPath,
              worktreeBranch: branch,
              baseBranch: base,
              carryUncommitted: Boolean(carryUncommitted),
            },
            false,
          )
        }
      />
      <RepoScriptsDialog
        open={dialog === "scripts"}
        scope={scope}
        repoPath={thread.folderPath}
        repoName={repoDisplayName}
        onClose={close}
      />
      <PullRequestDialog
        open={dialog === "pull"}
        threadId={thread.id}
        repositoryName={repoDisplayName}
        onClose={close}
      />
      <BuildFoldersDialog
        open={dialog === "folders"}
        account={account}
        scope={scope}
        thread={thread}
        onClose={close}
      />
      <ChatRoleChangeDialog
        open={dialog === "role"}
        onOpenChange={(open) => setDialog(open ? "role" : null)}
        account={account}
        conversationId={thread.id}
        title={thread.title}
        parentCandidates={allThreads
          .filter((item) => !item.archived && item.id !== thread.id)
          .map((item) => ({
            id: item.id,
            title: item.title,
            folderName: item.folderName,
          }))}
        onApplied={(record) => {
          updateBuildThread(
            scope,
            thread.id,
            { parentThreadId: record.role === "worker" ? record.parentConversationId : undefined },
            false,
          );
        }}
      />
      <AutobuildDialog
        open={dialog === "autobuild"}
        conversationId={thread.id}
        spaceId={spaceWindow().spaceId}
        initialGoal={thread.title}
        onLaunch={(prompt) => sendWorkflowPrompt(prompt, "Autobuild rubric loop placed in draft.")}
        onClose={close}
      />
      <DebateDialog
        open={dialog === "debate"}
        spaceId={spaceWindow().spaceId}
        onStart={(prompt) => sendWorkflowPrompt(prompt, "Agent debate placed in draft.")}
        onClose={close}
      />
      {mayShareChat ? (
        <ShareBuildChatDialog
          open={dialog === "share"}
          onOpenChange={(open) => setDialog(open ? "share" : null)}
          account={account}
          thread={thread}
        />
      ) : null}
    </>
  );

  return {
    header,
    dialogs,
    openDialog: setDialog,
    openShare: mayShareChat ? () => setDialog("share") : undefined,
    /** What can be done with the thread's folder. Only for one on this computer. */
    folderActions: local
      ? {
          openInEditor: editorFolder ? () => void editor.begin() : undefined,
          show: showFolder,
          editScripts: () => setDialog("scripts"),
        }
      : undefined,
  };
}
