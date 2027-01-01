import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import type { EngineRunFile, TerminalAgentId } from "@features/agents";
import {
  seedEngineChoices,
  useComposerChoices,
  useEngineLastModels,
} from "@features/agents/composerControls";
import { hostLabel } from "@features/agents/remote-projects";
import { getWorktreeDefaults } from "@features/settings";
import { invoke } from "@api/native/invoke";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { expandWorkflowSkillPrompt } from "@misty/agent-kit/composer/workflowSkills";
import { spaceWindow } from "@app/windows";
import { settleMachinePlace } from "./machine/runPlace";
import {
  autoTitleFromPrompt,
  noteThreadEngine,
  updateBuildThread,
  type BuildThread,
} from "./buildThreads";
import type { ScriptTrustPrompt } from "./ScriptTrustDialog";
import { trustScriptConfig } from "./scriptTrust";
import { getRepoWorktreePrefix } from "./worktreePrefs";
import { readRepoMistyConfig } from "./worktreeSettle";
import { readWorktreeSetup, runWorktreeSetupVisible } from "./worktreeSetup";
import type { WorktreeSetupProgress } from "./WorktreeSetupCard";
import {
  addRepoWorktreeUnique,
  branchNameFromPrompt,
  failureText,
  resolveEffectiveBranchPrefix,
} from "./worktrees";
import { filesToSend, type ChatFile } from "./workspaces/chatFiles";
import { registerNewChat } from "./workspaces/newChat";
import type { WorkspaceFolder } from "./workspaces/workspaceFolder";

export type PendingSetupHook = ScriptTrustPrompt & { worktreePath: string };

interface DeferredDelivery {
  text: string;
  fromComposer?: { draft: string; files: ChatFile[] };
  targetFolder: string;
  nextBranch?: string;
  nextTitle: string;
  engine: TerminalAgentId;
}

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
    override?: {
      folder?: string;
      engine?: string;
      title?: string;
      onRestoreDraft?: () => void;
    },
  ): Promise<{ ok: boolean; error?: string }>;
  setDraft(value: string | ((current: string) => string)): void;
  setFiles(files: ChatFile[]): void;
}) {
  const [sending, setSending] = useState(false);
  const [pendingHook, setPendingHook] = useState<PendingSetupHook | null>(null);
  const [runningHook, setRunningHook] = useState(false);
  const [setupProgress, setSetupProgress] = useState<WorktreeSetupProgress | null>(null);
  const deferredRef = useRef<DeferredDelivery | null>(null);
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const dispatchFinalPrompt = useCallback(
    async (delivery: DeferredDelivery) => {
      try {
        const sentFiles = delivery.fromComposer
          ? filesToSend(delivery.fromComposer.files)
          : undefined;
        const expandedText = expandWorkflowSkillPrompt(delivery.text, {
          spaceId: spaceWindow().spaceId,
          folderPath: delivery.targetFolder,
          branch: delivery.nextBranch || folder?.git?.branch || undefined,
        });
        const restoreDraft = delivery.fromComposer
          ? () => {
              setDraft((cur) => cur || delivery.fromComposer!.draft);
              setFiles(delivery.fromComposer!.files);
            }
          : undefined;
        const result = await sendPrompt(expandedText, sentFiles, {
          folder: delivery.targetFolder,
          engine: delivery.engine,
          title: delivery.nextTitle,
          onRestoreDraft: restoreDraft,
        });
        if (!result.ok && result.error) {
          restoreDraft?.();
          notify({ tone: "error", message: result.error });
        }
      } catch (cause) {
        if (delivery.fromComposer) {
          setDraft((cur) => cur || delivery.fromComposer!.draft);
          setFiles(delivery.fromComposer.files);
        }
        notify({ tone: "error", message: failureText(cause) });
      }
    },
    [folder?.git?.branch, sendPrompt, setDraft, setFiles],
  );

  const runSetupHook = useCallback(
    async (repoRoot: string, worktreePath: string, command: string): Promise<boolean> => {
      const runId = `setup_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
      setRunningHook(true);
      setSetupProgress({
        status: "running",
        runId,
        repoPath: repoRoot,
        worktreePath,
        command,
        output: "",
        waitingPrompt: Boolean(deferredRef.current),
      });
      try {
        const outcome = await runWorktreeSetupVisible(runId, repoRoot, worktreePath, (chunk) => {
          if (!mounted.current) return;
          setSetupProgress((cur) =>
            cur && cur.runId === runId ? { ...cur, output: cur.output + chunk } : cur,
          );
        });
        if (!mounted.current) return outcome.ok;
        setSetupProgress({
          status: outcome.ok ? "succeeded" : "failed",
          runId,
          repoPath: repoRoot,
          worktreePath,
          command: outcome.command || command,
          output: outcome.output,
          error: outcome.error ?? undefined,
          waitingPrompt: Boolean(deferredRef.current),
        });
        if (!outcome.ok && outcome.error) {
          notify({ tone: "error", message: outcome.error });
        }
        return outcome.ok;
      } catch (error) {
        const message = failureText(error);
        if (mounted.current) {
          setSetupProgress((cur) =>
            cur && cur.runId === runId
              ? { ...cur, status: "failed", error: message }
              : {
                  status: "failed",
                  runId,
                  repoPath: repoRoot,
                  worktreePath,
                  command,
                  output: "",
                  error: message,
                  waitingPrompt: Boolean(deferredRef.current),
                },
          );
          notify({ tone: "error", message });
        }
        return false;
      } finally {
        if (mounted.current) setRunningHook(false);
      }
    },
    [],
  );

  const flushDeferredPrompt = useCallback(async () => {
    const waiting = deferredRef.current;
    if (!waiting) return;
    deferredRef.current = null;
    setSetupProgress((cur) => (cur ? { ...cur, waitingPrompt: false } : null));
    setSending(true);
    try {
      await dispatchFinalPrompt(waiting);
    } finally {
      if (mounted.current) setSending(false);
    }
  }, [dispatchFinalPrompt]);

  const retrySetup = useCallback(() => {
    if (!setupProgress || runningHook) return;
    const { repoPath, worktreePath, command } = setupProgress;
    void runSetupHook(repoPath, worktreePath, command).then((ok) => {
      if (ok && deferredRef.current) {
        void flushDeferredPrompt();
      }
    });
  }, [flushDeferredPrompt, runSetupHook, runningHook, setupProgress]);

  const trustAndRunPendingHook = useCallback(() => {
    if (!pendingHook) return;
    const hook = pendingHook;
    setPendingHook(null);
    void trustScriptConfig(scope, hook.repoPath, hook.file, hook.sha256).then(
      () =>
        runSetupHook(hook.repoPath, hook.worktreePath, hook.command).then((ok) => {
          if (ok && deferredRef.current) {
            void flushDeferredPrompt();
          }
        }),
      (error) => {
        if (mounted.current) notify({ tone: "error", message: failureText(error) });
      },
    );
  }, [flushDeferredPrompt, pendingHook, runSetupHook, scope]);

  const dismissPendingHook = useCallback(() => {
    setPendingHook(null);
    if (deferredRef.current) {
      void flushDeferredPrompt();
    }
  }, [flushDeferredPrompt]);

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
        let setupToWait: (ScriptTrustPrompt & { trusted: boolean; worktreePath: string }) | null =
          null;
        if (!thread.started) {
          if (
            (thread.worktreeMode === "worktree" || thread.worktreeMode === "machine") &&
            thread.checkoutPath === thread.folderPath &&
            folder?.git
          ) {
            let desiredBranch = thread.worktreeBranch?.trim();
            if (!desiredBranch) {
              const repoOverride = getRepoWorktreePrefix(scope, thread.folderPath);
              const mistyCfg =
                repoOverride === undefined ? await readRepoMistyConfig(thread.folderPath) : null;
              const personalPrefix = getWorktreeDefaults().branchPrefix;
              const effective = resolveEffectiveBranchPrefix({
                repoOverride,
                mistyJsonPrefix: mistyCfg?.worktree?.branchPrefix,
                personalPrefix,
              });
              desiredBranch = branchNameFromPrompt(text, { prefix: effective.prefix });
            }
            const { worktree: created, branch: resolvedBranch } = await addRepoWorktreeUnique(
              account,
              thread.folderPath,
              desiredBranch,
              { base: thread.baseBranch },
            );
            targetFolder = created.path;
            nextBranch = created.branch?.replace(/^refs\/heads\//, "") || resolvedBranch;
            if (thread.carryUncommitted) {
              await invoke("host_worktree_carry_uncommitted", {
                account,
                sourceRepo: thread.folderPath,
                targetWorktree: created.path,
              });
            }
            // The chat's own computer runs the setup commands itself, after its owner has read them.
            const setup =
              thread.worktreeMode === "machine"
                ? null
                : await readWorktreeSetup(scope, thread.folderPath);
            if (setup) {
              setupToWait = { ...setup, worktreePath: created.path };
            }
          }
          if (thread.worktreeMode === "machine") {
            // Kept first, so sending again after a refusal goes on in the same checkout.
            updateBuildThread(scope, thread.id, {
              checkoutPath: targetFolder,
              worktreeBranch: nextBranch,
            });
            await settleMachinePlace(thread, targetFolder);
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
            engines: [selectedEngine],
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
          noteThreadEngine(scope, thread.id, selectedEngine);
          updateBuildThread(scope, thread.id, { engine: selectedEngine });
        }

        const chosenModel = useComposerChoices.getState().byConversation[thread.id]?.model;
        if (chosenModel) {
          useEngineLastModels.getState().remember(selectedEngine, chosenModel);
        } else if (!thread.started) {
          seedEngineChoices(account, thread.id, selectedEngine);
        }

        const delivery: DeferredDelivery = {
          text,
          fromComposer,
          targetFolder,
          nextBranch,
          nextTitle,
          engine: selectedEngine,
        };

        if (setupToWait) {
          deferredRef.current = delivery;
          if (setupToWait.trusted) {
            const ok = await runSetupHook(
              setupToWait.repoPath,
              setupToWait.worktreePath,
              setupToWait.command,
            );
            if (ok && deferredRef.current) {
              const ready = deferredRef.current;
              deferredRef.current = null;
              setSetupProgress((cur) => (cur ? { ...cur, waitingPrompt: false } : null));
              await dispatchFinalPrompt(ready);
            }
          } else if (mounted.current) {
            setPendingHook({
              repoPath: setupToWait.repoPath,
              file: setupToWait.file,
              sha256: setupToWait.sha256,
              scriptName: setupToWait.scriptName,
              command: setupToWait.command,
              worktreePath: setupToWait.worktreePath,
            });
          }
          return;
        }

        await dispatchFinalPrompt(delivery);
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
      dispatchFinalPrompt,
      folder?.git,
      folder?.path,
      folderName,
      hasActiveOption,
      runSetupHook,
      scope,
      selectedEngine,
      sending,
      setDraft,
      setFiles,
      thread,
    ],
  );

  return {
    sending,
    pendingHook,
    runningHook,
    setupProgress,
    retrySetup,
    continueDespiteSetupFailure: () => void flushDeferredPrompt(),
    dismissSetup: () => setSetupProgress(null),
    dismissPendingHook,
    trustAndRunPendingHook,
    deliverPrompt,
  };
}
