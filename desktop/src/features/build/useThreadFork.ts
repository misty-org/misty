import { useCallback, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { notify } from "@misty-ui/desktop";
import type { TerminalAgentId } from "@features/agents";
import { useComposerChoices } from "@features/agents/composerControls";
import {
  type GlobalAiMessage,
  type ChatForkSubmitChoice,
  type ForkHostOption,
  cloneTurnsForFork,
  sliceTurnsUpToMessage,
} from "@features/agents/transcript";
import { useHostsStore } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { hostLabel } from "@features/agents/remote-projects";
import { savedConversations, uploadSoon } from "@features/agents/sessions";
import { threadForkPrepare } from "@api/native/threadFork";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { settleMachinePlace } from "./machine/runPlace";
import {
  buildThreadPath,
  createBuildThread,
  removeBuildThread,
  updateBuildThread,
  type BuildThread,
} from "./buildThreads";
import { addRepoWorktree } from "./worktrees";
import { registerNewChat } from "./workspaces/newChat";
import { useWorkspaceStructuredSessionStore } from "./workspaces/workspaceStructuredSessionStore";
import { replyInChat } from "./workspaces/UseChatReply";
import type { WorkspaceFolder } from "./workspaces/workspaceFolder";
import type { LocalRepositoryEntry } from "./repositoryRegistry";

/** Starting another thread from this one: a copy of it up to a message, or one that answers a quote. */
export function useThreadFork({
  account,
  scope,
  thread,
  selectedEngine,
  runs,
  folder,
  checkout,
  repos,
  localDeviceLabel,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  selectedEngine?: TerminalAgentId;
  runs: Parameters<typeof sliceTurnsUpToMessage>[0];
  folder?: WorkspaceFolder;
  checkout?: string;
  repos: readonly LocalRepositoryEntry[];
  localDeviceLabel?: string;
}) {
  const hostDevices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  const navigate = useNavigate();
  const [forkMessage, setForkMessage] = useState<GlobalAiMessage | null>(null);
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

  const forkHosts = useMemo<ForkHostOption[]>(() => {
    const map = new Map<string, ForkHostOption>();
    map.set("local", { id: "local", label: localDeviceLabel || "This computer", online: true });
    for (const dev of hostDevices) {
      if (
        dev.revoked_at ||
        dev.id === currentDeviceId ||
        !["macos", "windows", "linux"].includes(dev.platform.toLowerCase())
      ) {
        continue;
      }
      const id = `device:${dev.id}`;
      map.set(id, {
        id,
        label: dev.name || dev.id,
        online: Boolean(dev.host_online ?? dev.online),
      });
    }
    for (const repo of repos) {
      if (repo.executionHostId && !map.has(repo.executionHostId)) {
        map.set(repo.executionHostId, {
          id: repo.executionHostId,
          label: hostLabel(repo.executionHostId),
          online: true,
        });
      }
    }
    return [...map.values()];
  }, [currentDeviceId, hostDevices, localDeviceLabel, repos]);

  const handleForkSubmit = useCallback(
    async (choice: ChatForkSubmitChoice) => {
      const cut = sliceTurnsUpToMessage(runs, forkMessage);
      let targetCheckout = choice.checkoutPath;
      let targetBranch = choice.sameCheckout ? thread.worktreeBranch : undefined;
      let targetMode: "local" | "worktree" | "machine" =
        choice.checkoutMode === "worktree"
          ? "worktree"
          : choice.sameCheckout
            ? thread.worktreeMode === "local" || thread.worktreeMode === "machine"
              ? thread.worktreeMode
              : "worktree"
            : "local";
      if (choice.checkoutMode === "worktree" && choice.branch) {
        const createdWt = await addRepoWorktree(account, choice.repoPath, choice.branch, {
          newBranch: true,
          base: thread.baseBranch,
        });
        targetCheckout = createdWt.path;
        targetBranch = createdWt.branch?.replace(/^refs\/heads\//, "") || choice.branch;
        targetMode = "worktree";
      }
      const created = createBuildThread(scope, {
        folderId: choice.folderId,
        folderPath: choice.repoPath,
        checkoutPath: targetCheckout,
        worktreeMode: targetMode,
        worktreeBranch: targetBranch,
        baseBranch: thread.baseBranch,
        title: choice.title,
        engine: choice.engine as TerminalAgentId,
      });
      try {
        await settleMachinePlace(created, targetCheckout);
        const forkResult = await threadForkPrepare({
          sourceConversationId: thread.id,
          targetConversationId: created.id,
          sourceEngine: selectedEngine ?? "claude",
          targetEngine: choice.engine,
          sourceFolder: folder?.path ?? checkout ?? thread.checkoutPath,
          targetFolder: targetCheckout,
          atRunId: cut.atRunId,
        });
        updateBuildThread(scope, created.id, {
          started: true,
          customTitle: true,
          title: choice.title,
          engine: choice.engine as TerminalAgentId,
          checkoutPath: targetCheckout,
          worktreeMode: targetMode,
          worktreeBranch: targetBranch,
        });
        const { byConversation, choose } = useComposerChoices.getState();
        const prevChoices = byConversation[thread.id];
        if (prevChoices && choice.engine === selectedEngine) {
          choose(account, created.id, prevChoices);
        }
        const cloned = cloneTurnsForFork(cut.sourceTurns, created.id, created.id);
        if (cloned.length) {
          useWorkspaceStructuredSessionStore.getState().showSaved(created.id, cloned);
          if (savedConversations.available() && account) {
            await savedConversations.save(
              account,
              {
                id: created.id,
                workspaceId: created.id,
                engineId: choice.engine,
                title: choice.title,
                folder: targetCheckout,
              },
              cloned,
            );
            uploadSoon();
          }
        }
        const targetHostId = parseRemoteFolder(targetCheckout)?.hostId;
        registerNewChat({
          account,
          sessionId: created.id,
          workspaceId: created.id,
          workspaceName: choice.folderName,
          checkout: targetBranch || folder?.git?.branch || undefined,
          agentName: choice.title,
          engine: choice.engine,
          device: targetHostId ? { id: targetHostId, name: hostLabel(targetHostId) } : undefined,
          working: false,
        });
        notify({ message: forkResult.note ?? "Forked conversation." });
        navigate(buildThreadPath(created.id));
      } catch (cause) {
        removeBuildThread(scope, created.id);
        throw cause;
      }
    },
    [
      account,
      checkout,
      forkMessage,
      navigate,
      scope,
      selectedEngine,
      runs,
      thread,
      folder?.git?.branch,
      folder?.path,
    ],
  );

  return { forkMessage, setForkMessage, forkHosts, handleForkSubmit, newThreadFrom };
}
