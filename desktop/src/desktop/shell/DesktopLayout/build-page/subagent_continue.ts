import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import type { StructuredRunEvent } from "@misty/work/bots/structured_transcript";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { itemEvent, recordsItem } from "@misty/work/turns/recorded_items";
import { helperName } from "@misty/work/turns/turn_body";
import type { Item } from "@misty/work/turns/turn_item_types";
import { readAPIAccountId } from "@/api/client/session";
import { globalScopeKey } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import {
  buildThreadPath,
  createBuildThread,
  getBuildThreadsState,
  removeBuildThread,
  updateBuildThread,
} from "./build_threads";
import { getLocalRepositories, repositoryNameFromPath } from "./repository_registry";
import { registerNewChat } from "./workspaces/new_chat";
import { useWorkspaceStructuredSessionStore } from "./workspaces/workspace_structured_session_store";
import type { TerminalAgentId } from "@/features/agents";
import { useComposerChoices } from "@/features/agents/composer_controls";
import { agentAccountId } from "@/features/agents/run_events";
import { currentProfile, currentWindowId } from "@/features/app-windows";
import { hostLabel } from "@/features/remote-projects";
import { savedConversations, uploadSoon } from "@/features/sessions";
import { subagentContinuePrepare } from "@/native/background_work";
import { threadForkPrepare } from "@/native/thread_fork";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  subagentContinuePort,
  type SubagentContinueInput,
  type SubagentContinueOutcome,
} from "@/shared/lib/subagent_continue_port";

function currentAccountId(): string {
  return readAPIAccountId() || agentAccountId();
}

function currentScope(): string {
  return globalScopeKey(currentAccountId(), currentProfile().id, currentWindowId());
}

function isSupportedEngine(engine: string | undefined): engine is "claude" | "codex" {
  return engine === "claude" || engine === "codex";
}

function cleanTitle(raw: string): string {
  const firstLine =
    raw
      .split(/\r?\n/)
      .map((line) => line.trim())
      .find(Boolean) ?? "";
  const compact = firstLine.replace(/\s+/g, " ").trim();
  if (!compact) return "Subagent chat";
  return compact.length > 72 ? compact.slice(0, 72).trimEnd() : compact;
}

function subagentLinkKey(parentRunId: string | undefined, helperId: string): string {
  return `subagent:${parentRunId ?? "turn"}:${helperId}`.slice(0, 128);
}

function buildSeededAssistantSummary(input: SubagentContinueInput): string {
  const sections: string[] = [];
  if (input.helper.steps.length > 0) {
    const stepLines = input.helper.steps.map((step) => {
      const detail = step.detail ? ` ${step.detail}` : "";
      const suffix = step.state === "failed" ? " (failed)" : "";
      return `- ${step.name}${detail}${suffix}`;
    });
    sections.push(`### Tool summary\n${stepLines.join("\n")}`);
  }
  const finalOutput =
    (input.subagentItem?.type === "subagent" ? input.subagentItem.result : undefined)?.trim() ||
    input.helper.summary?.trim();
  if (finalOutput) {
    sections.push(finalOutput);
  }
  if (sections.length === 0) {
    sections.push("Subagent finished with no final message.");
  }
  return sections.join("\n\n");
}

function buildOpeningTurn(
  input: SubagentContinueInput,
  targetConversationId: string,
  account: string,
): ConversationTurn {
  const nowIso = new Date().toISOString();
  const safeId = input.helper.id.replace(/[^A-Za-z0-9_-]/g, "").slice(-12) || "sub";
  const runId = `subagent_${targetConversationId.slice(-10)}_${safeId}`;
  const prompt =
    (input.subagentItem?.type === "subagent" ? input.subagentItem.prompt : undefined)?.trim() ||
    helperName(input.helper);

  let seq = 1;
  const events: StructuredRunEvent[] = [
    {
      run_id: runId,
      seq: seq++,
      kind: "accepted",
      timestamp: nowIso,
      payload: {},
    },
  ];

  const childItems = (input.childItems ?? []).filter((item) => recordsItem(item));
  for (const child of childItems) {
    const clonedItem: Item = {
      ...child,
      threadId: targetConversationId,
      turnId: runId,
      parentId: null,
    };
    events.push({
      run_id: runId,
      seq: seq++,
      kind: itemEvent,
      timestamp: nowIso,
      payload: { item: clonedItem },
    });
  }

  const replyText = buildSeededAssistantSummary(input);
  events.push({
    run_id: runId,
    seq: seq++,
    kind: "text_delta",
    timestamp: nowIso,
    payload: {
      item_id: `${runId}_reply`,
      delta: replyText,
    },
  });

  events.push({
    run_id: runId,
    seq: seq++,
    kind: "completed",
    timestamp: nowIso,
    payload: {},
  });

  return {
    run: {
      id: runId,
      owner_user_id: account || "local",
      session_id: targetConversationId,
      workspace_id: targetConversationId,
      prompt,
      created_at: nowIso,
    },
    events,
    nextSeq: seq,
    status: "completed",
  };
}

export function canContinueSubagentInBuild(conversationId: string): boolean {
  if (!conversationId) return false;
  const scope = currentScope();
  const thread = getBuildThreadsState(scope).threads.find(
    (item) => !item.archived && item.id === conversationId,
  );
  return Boolean(thread && isSupportedEngine(thread.engine));
}

export async function continueSubagentAsBuildChat(
  input: SubagentContinueInput,
): Promise<SubagentContinueOutcome> {
  const account = currentAccountId();
  const scope = currentScope();
  const state = getBuildThreadsState(scope);
  const sourceThread = state.threads.find(
    (item) => !item.archived && item.id === input.sourceConversationId,
  );
  if (!sourceThread) {
    throw new Error("This thread is no longer open.");
  }
  if (!isSupportedEngine(sourceThread.engine)) {
    throw new Error("Only Claude and Codex subagents can be continued as a chat.");
  }

  const linkKey = subagentLinkKey(input.parentRunId, input.helper.id);
  const existing = state.threads.find(
    (item) =>
      !item.archived &&
      item.startedBy?.conversationId === sourceThread.id &&
      item.startedBy?.runId === linkKey,
  );
  if (existing) {
    requestOpenRoute(buildThreadPath(existing.id));
    return {
      threadId: existing.id,
      reused: true,
      mode: "seeded",
    };
  }

  const engine = sourceThread.engine as TerminalAgentId;
  const title = cleanTitle(helperName(input.helper));
  const folder = sourceThread.checkoutPath || sourceThread.folderPath;
  const repoName =
    getLocalRepositories(scope).find((repo) => repo.id === sourceThread.folderId)?.name ??
    repositoryNameFromPath(sourceThread.folderPath);

  const created = createBuildThread(scope, {
    folderId: sourceThread.folderId,
    folderPath: sourceThread.folderPath,
    checkoutPath: sourceThread.checkoutPath,
    worktreeMode: sourceThread.worktreeMode,
    worktreeBranch: sourceThread.worktreeBranch,
    baseBranch: sourceThread.baseBranch,
    title,
    engine,
    parentThreadId: sourceThread.id,
    startedBy: {
      conversationId: sourceThread.id,
      runId: linkKey,
    },
    deviceId: sourceThread.deviceId,
    deviceName: sourceThread.deviceName,
  });

  try {
    let mode: SubagentContinueOutcome["mode"] = "seeded";
    let note: string | undefined;

    const nativeSubagent = await subagentContinuePrepare({
      sourceConversationId: sourceThread.id,
      targetConversationId: created.id,
      engine: sourceThread.engine,
      folder,
      subagentId: input.helper.id,
      subagentSessionId: input.subagentSessionId ?? null,
    });

    if (nativeSubagent.mode === "subagent_native_fork") {
      mode = "subagent_native_fork";
      note = nativeSubagent.note;
    } else {
      try {
        const forked = await threadForkPrepare({
          sourceConversationId: sourceThread.id,
          targetConversationId: created.id,
          sourceEngine: sourceThread.engine,
          targetEngine: sourceThread.engine,
          sourceFolder: folder,
          targetFolder: folder,
          atRunId: input.parentRunId ?? null,
        });
        mode = forked.mode;
        note = forked.note;
      } catch {
        // Seeded transcript continuation still works cleanly when native fork is unavailable.
        mode = "seeded";
      }
    }

    updateBuildThread(scope, created.id, {
      started: true,
      customTitle: true,
      title,
      engine,
      parentThreadId: sourceThread.id,
    });

    const { byConversation, choose } = useComposerChoices.getState();
    const prevChoices = byConversation[sourceThread.id];
    if (prevChoices) {
      choose(account, created.id, prevChoices);
    }

    const openingTurn = buildOpeningTurn(input, created.id, account);
    useWorkspaceStructuredSessionStore.getState().showSaved(created.id, [openingTurn]);
    if (savedConversations.available() && account) {
      await savedConversations.save(
        account,
        {
          id: created.id,
          workspaceId: created.id,
          engineId: sourceThread.engine,
          title,
          folder,
        },
        [openingTurn],
      );
      uploadSoon();
    }

    const remoteHostId = parseRemoteFolder(folder)?.hostId;
    registerNewChat({
      account,
      sessionId: created.id,
      workspaceId: created.id,
      workspaceName: repoName,
      checkout: sourceThread.worktreeBranch,
      agentName: title,
      engine: sourceThread.engine,
      device: remoteHostId ? { id: remoteHostId, name: hostLabel(remoteHostId) } : undefined,
      working: false,
    });

    requestOpenRoute(buildThreadPath(created.id));
    return {
      threadId: created.id,
      reused: false,
      mode,
      note,
    };
  } catch (cause) {
    removeBuildThread(scope, created.id);
    throw cause;
  }
}

export function provideSubagentContinue(): void {
  subagentContinuePort.provide({
    canContinue: canContinueSubagentInBuild,
    continueAsChat: continueSubagentAsBuildChat,
  });
}
