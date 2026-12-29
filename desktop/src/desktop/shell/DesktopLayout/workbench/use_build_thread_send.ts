import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import type { EngineRunFile, TerminalAgentId } from "@/features/agents";
import { hostLabel } from "@/features/remote-projects";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { autoTitleFromPrompt, updateBuildThread, type BuildThread } from "./build_threads";
import type { ScriptTrustPrompt } from "./ScriptTrustDialog";
import { trustScriptConfig } from "./script_trust";
import { readWorktreeSetup, runWorktreeSetup } from "./worktree_setup";
import { addRepoWorktree, branchNameFromPrompt, failureText } from "./worktrees";
import { filesToSend, type ChatFile } from "./workspaces/chat_files";
import { registerNewChat } from "./workspaces/new_chat";
import type { WorkspaceFolder } from "./workspaces/workspace_folder";

export type PendingSetupHook = ScriptTrustPrompt & { worktreePath: string };

export function useBuildThreadSender({
  account,
  scope,
  thread,
  folderName,
  folder,
  selectedEngine,
  hasActiveOption,
  sendPrompt,
  setDraft,
  setFiles,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  folderName: string;
  folder?: WorkspaceFolder;
  selectedEngine?: TerminalAgentId;
  hasActiveOption: boolean;
  sendPrompt(
    text: string,
    files?: EngineRunFile[],
    override?: { folder?: string; engine?: string; title?: string },
  ): Promise<{ ok: boolean; error?: string }>;
  setDraft(value: string | ((current: string) => string)): void;
  setFiles(files: ChatFile[]): void;
}) {
  const [sending, setSending] = useState(false);
  const [pendingHook, setPendingHook] = useState<PendingSetupHook | null>(null);
  const [runningHook, setRunningHook] = useState(false);
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const runSetupHook = useCallback(async (repoRoot: string, worktreePath: string) => {
    setRunningHook(true);
    try {
      await runWorktreeSetup(repoRoot, worktreePath);
    } catch (error) {
      if (mounted.current) notify({ tone: "error", message: failureText(error) });
    } finally {
      if (mounted.current) setRunningHook(false);
    }
  }, []);

  const trustAndRunPendingHook = useCallback(() => {
    if (!pendingHook) return;
    const hook = pendingHook;
    setPendingHook(null);
    void trustScriptConfig(scope, hook.repoPath, hook.file, hook.sha256).then(
      () => runSetupHook(hook.repoPath, hook.worktreePath),
      (error) => {
        if (mounted.current) notify({ tone: "error", message: failureText(error) });
      },
    );
  }, [pendingHook, runSetupHook, scope]);

  const deliverPrompt = useCallback(
    async (text: string, fromComposer?: { draft: string; files: ChatFile[] }) => {
      if (sending) return;
      if (!selectedEngine) {
        notify({
          tone: "error",
          message: "Choose a model before sending a message.",
        });
        return;
      }
      if (!hasActiveOption) {
        notify({
          tone: "error",
          message: "Install and sign in to a coding agent in Hub › Agents first.",
        });
        return;
      }
      let targetFolder = folder?.path ?? thread.checkoutPath;
      if (!targetFolder) {
        notify({ tone: "error", message: "This folder isn't available." });
        return;
      }
      setSending(true);
      if (fromComposer) {
        setDraft("");
        setFiles([]);
      }
      try {
        let nextBranch = thread.worktreeBranch;
        let nextTitle = thread.title;
        if (!thread.started) {
          if (
            thread.worktreeMode === "worktree" &&
            thread.checkoutPath === thread.folderPath &&
            folder?.git
          ) {
            const branch = thread.worktreeBranch || branchNameFromPrompt(text);
            const created = await addRepoWorktree(account, thread.folderPath, branch, {
              newBranch: true,
              base: thread.baseBranch,
            });
            targetFolder = created.path;
            nextBranch = created.branch?.replace(/^refs\/heads\//, "") || branch;
            const setup = await readWorktreeSetup(scope, thread.folderPath);
            if (setup?.trusted) {
              void runSetupHook(thread.folderPath, created.path);
            } else if (setup && mounted.current) {
              setPendingHook({ ...setup, worktreePath: created.path });
            }
          }
          if (!thread.customTitle) {
            nextTitle = autoTitleFromPrompt(text);
          }
          updateBuildThread(scope, thread.id, {
            started: true,
            checkoutPath: targetFolder,
            worktreeBranch: nextBranch,
            title: nextTitle,
            engine: selectedEngine,
          });
          const hostId = parseRemoteFolder(targetFolder)?.hostId;
          registerNewChat({
            account,
            sessionId: thread.id,
            workspaceId: thread.id,
            workspaceName: folderName,
            checkout: nextBranch || folder?.git?.branch || undefined,
            agentName: nextTitle,
            engine: selectedEngine,
            device: hostId ? { id: hostId, name: hostLabel(hostId) } : undefined,
            working: true,
          });
        } else {
          updateBuildThread(scope, thread.id, { engine: selectedEngine });
        }

        const sentFiles = fromComposer ? filesToSend(fromComposer.files) : undefined;
        const result = await sendPrompt(text, sentFiles, {
          folder: targetFolder,
          engine: selectedEngine,
          title: nextTitle,
        });
        if (!result.ok && result.error) {
          if (fromComposer) {
            setDraft((cur) => cur || fromComposer.draft);
            setFiles(fromComposer.files);
          }
          notify({ tone: "error", message: result.error });
        }
      } catch (cause) {
        if (fromComposer) {
          setDraft((cur) => cur || fromComposer.draft);
          setFiles(fromComposer.files);
        }
        notify({ tone: "error", message: failureText(cause) });
      } finally {
        if (mounted.current) setSending(false);
      }
    },
    [
      account,
      folder?.git,
      folder?.path,
      folderName,
      hasActiveOption,
      runSetupHook,
      scope,
      selectedEngine,
      sendPrompt,
      sending,
      setDraft,
      setFiles,
      thread,
    ],
  );

  return {
    sending,
    deliverPrompt,
    pendingHook,
    runningHook,
    dismissPendingHook: () => setPendingHook(null),
    trustAndRunPendingHook,
  };
}
