import { useEffect, useRef, useState } from "react";
import type { CoordinatorAnswer, CoordinatorRun, WorkerDockReview } from "@misty/ui";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import {
  currentProfile,
  currentWindowId,
  spaceWindow,
  useProfileWindowStore,
  useSpaceWindowStore,
} from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { ChannelTaskRuns } from "./channel_task_runs";

export interface WorkerPrompts {
  workerId: string;
  prompts: string[];
  advice?: { prompt: string; reason: string; choice: "approve" | "deny" };
}
type Change = CoordinatorAnswer | (WorkerDockReview & { verify: () => void });
interface History {
  key: string;
  signal: AbortSignal;
  current?: string;
  runs: (CoordinatorRun & { waiting: WorkerPrompts[] })[];
}

export function useCoordinatorHistory(
  conversationId: string,
  parentId?: string,
  channel?: ChannelTaskRuns,
) {
  const account = useMistyStore((state) => state.accountId);
  const localSpace = useMistyStore(
    (state) => state.conversations.find((c) => c.id === conversationId)?.spaceId,
  );
  const localAgent = useMistyStore(
    (state) => state.conversations.find((c) => c.id === conversationId)?.agentId,
  );
  const space = channel ? channel.spaceId : localSpace;
  const agentId = channel ? channel.agentId : localAgent;
  const channelId = channel?.channelId;
  const live = channel?.runs.at(-1)?.live;
  const available = !channel || channel.account === account;
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  const identity = useSpaceWindowStore((state) => state.identity);
  const session = readAPISessionGeneration();
  const key = JSON.stringify([
    account,
    space,
    agentId,
    conversationId,
    parentId,
    channelId,
    live,
    available,
    profile,
    windowId,
    identity.spaceId,
    session,
  ]);
  const [snapshot, setSnapshot] = useState<History>();
  const active = useRef<{
    key: string;
    load: (answer?: Change) => Promise<void>;
  } | null>(null);
  useEffect(() => {
    if (!available || !parentId || !account || !hasTauriInternals()) return;
    const controller = new AbortController();
    let latest = 0;
    let busy = false;
    const load = async (answer?: Change) => {
      const sequence = ++latest;
      busy = true;
      try {
        const { threadRuns } = await import("@/features/agents/tools/orchestration/host");
        const data = await threadRuns(parentId, conversationId, controller.signal, answer, {
          account,
          agentId,
          spaceId: space ?? "",
          ...(channelId ? { channelId } : {}),
        });
        if (sequence === latest && !controller.signal.aborted)
          setSnapshot((previous) =>
            !previous?.runs.length && !data.runs.length
              ? undefined
              : { key, signal: controller.signal, ...data },
          );
      } finally {
        if (sequence === latest) busy = false;
      }
    };
    const tick = () => {
      if (!busy && document.visibilityState !== "hidden")
        void load().catch(() => {
          if (!controller.signal.aborted) setSnapshot(undefined);
        });
    };
    active.current = { key, load };
    tick();
    const timer = window.setInterval(tick, 5000);
    window.addEventListener("focus", tick);
    return () => {
      active.current = null;
      controller.abort();
      window.clearInterval(timer);
      window.removeEventListener("focus", tick);
    };
  }, [account, space, agentId, key, parentId, conversationId, channelId, available]);
  const onResolve = async (answer: CoordinatorAnswer) => {
    if (
      !active.current ||
      active.current.key !== key ||
      (channel && (!parentId || !channel.owns(parentId)))
    )
      throw new Error("Reopen this chat.");
    await active.current.load(answer);
  };
  const data = snapshot?.key === key ? snapshot : undefined;
  const verifyOwner = () => {
    if (!data || !parentId || !account || !conversationId || !hasTauriInternals())
      throw new Error("Reopen this chat.");
    const state = useMistyStore.getState();
    const chat = state.conversations.find((row) => row.id === conversationId);
    const latest = chat?.messages.filter((m) => m.role === "assistant" && m.invocationId).at(-1);
    if (
      data.signal.aborted ||
      active.current?.key !== key ||
      isAPISessionTransitioning() ||
      readAPISessionGeneration() !== session ||
      currentProfile().id !== profile ||
      currentWindowId() !== windowId ||
      spaceWindow() !== identity ||
      (identity.spaceId ?? "") !== (space ?? "") ||
      agentAccountId() !== account ||
      state.accountId !== account ||
      (channel
        ? !channel.owns(parentId)
        : !chat ||
          chat.spaceId !== space ||
          chat.agentId !== agentId ||
          latest?.invocationId !== parentId)
    )
      throw new Error("Reopen this chat.");
  };
  const onAcknowledge = async (review: WorkerDockReview) => {
    verifyOwner();
    if (!active.current || active.current.key !== key) throw new Error("Reopen this chat.");
    await active.current.load({ ...review, verify: verifyOwner });
  };
  const onShowWorktree = async (runId: string, workerId: string) => {
    const worktree = (runs: CoordinatorRun[]) =>
      runs.find((run) => run.id === runId)?.retained?.find((worker) => worker.id === workerId)
        ?.worktreeId;
    const worktreeId = data && worktree(data.runs);
    const stale = () => new Error("Reopen the original chat.");
    if (
      !data ||
      !parentId ||
      !account ||
      !conversationId ||
      !hasTauriInternals() ||
      typeof worktreeId !== "string" ||
      !/^worker_[a-f0-9-]{36}$/.test(worktreeId)
    )
      throw stale();
    verifyOwner();
    // A worker can be released or replaced between Tasks polls. Recheck ownership
    // and the retained assignment before asking the host to reveal its folder.
    const { threadRuns } = await import("@/features/agents/tools/orchestration/host");
    verifyOwner();
    const fresh = await threadRuns(parentId, conversationId, data.signal, undefined, {
      account,
      agentId,
      spaceId: space ?? "",
      ...(channelId ? { channelId } : {}),
    });
    verifyOwner();
    if (worktree(fresh.runs) !== worktreeId) throw stale();
    await invoke("chat_folder_show", { conversation: worktreeId, account });
  };
  return {
    current: data?.current,
    runs: data?.runs ?? [],
    onResolve,
    onShowWorktree,
    onAcknowledge,
  };
}
