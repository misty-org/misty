import type { TerminalAgentId } from "@/features/agents";
import { hostLabel } from "@/features/remote-projects";
import { savedConversations, uploadSoon } from "@/features/sessions";
import {
  buildThreadPath,
  createBuildThread,
  removeBuildThread,
  updateBuildThread,
  type BuildCheckoutMode,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { addRepoWorktree } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { registerNewChat } from "@/desktop/shell/DesktopLayout/build-page/workspaces/new_chat";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import type { StructuredRunEvent } from "@misty/work/bots/structured_transcript";
import {
  turnIsOver,
  type ConversationTurn,
  type TurnStatus,
} from "@misty/work/conversation/saved_turns";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import {
  turnNote,
  turnTime,
  type SharedChat,
  type SharedTurn,
  type SharedWorkspace,
} from "@misty/work/spaces/shared_workspaces";
import { itemEvent } from "@misty/work/turns/recorded_items";
import type { SpacePeople } from "./shared_people";

export interface SharedCopyTarget {
  title: string;
  folderId: string;
  folderPath: string;
  folderName: string;
  checkoutMode: BuildCheckoutMode;
  branch?: string;
  baseBranch?: string;
  engine: TerminalAgentId;
}

export interface SharedCopySource {
  workspace: SharedWorkspace;
  chat: SharedChat;
  turns: readonly SharedTurn[];
  people: SpacePeople;
  spaceName?: string;
  /** Optional custom provenance header (used when copying a view-only shared Build chat). */
  provenance?: string;
}

export interface SharedCopyResult {
  thread: BuildThread;
  path: string;
  copiedTurns: number;
}

function safeTag(value: string): string {
  const cleaned = value.replace(/[^A-Za-z0-9_-]/g, "");
  return cleaned.slice(-10) || "turn";
}

/** Suggests a clean title for a private Build thread copied from a shared chat. */
export function defaultSharedCopyTitle(chatTitle: string, workspaceName: string): string {
  const cleanChat = chatTitle.trim();
  const base =
    cleanChat && cleanChat.toLowerCase() !== "new chat"
      ? cleanChat
      : workspaceName.trim() || "Shared chat";
  const prefixed = base.startsWith("Copy of ") ? base : `Copy of ${base}`;
  return prefixed.slice(0, 120);
}

/** Suggests a valid Git branch name for copying a shared chat into a new worktree. */
export function defaultSharedCopyBranch(label: string): string {
  const words = label
    .toLowerCase()
    .replace(/^copy\s+of\s+/i, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32)
    .replace(/-+$/g, "");
  const suffix =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().slice(0, 4)
      : Math.random().toString(36).slice(2, 6);
  return `copy/${words || "chat"}-${suffix}`;
}

function inSharedChat(turn: SharedTurn): boolean {
  return turn.state !== "queued" && !(turn.state === "canceled" && !turn.started_at && !turn.turn);
}

function provenanceNote(source: SharedCopySource): string {
  if (source.provenance?.trim()) return source.provenance.trim();
  const spacePart = source.spaceName ? ` in ${source.spaceName}` : "";
  const chatName = source.chat.title.trim() || "Chat";
  return `Copied from shared workspace “${source.workspace.name}”${spacePart} (${chatName}, branch ${source.workspace.branch}). Private continuation — nothing here is shared back.`;
}

function terminalSnapshotStatus(turn: SharedTurn): TurnStatus {
  switch (turn.state) {
    case "done":
      return turn.turn && turnIsOver(turn.turn.status) ? turn.turn.status : "completed";
    case "canceled":
      return "canceled";
    case "running":
      return "canceled";
    default:
      return "failed";
  }
}

function rewriteEventsForSnapshot(
  turn: SharedTurn,
  clonedRunId: string,
  targetConversationId: string,
  status: TurnStatus,
  note: string,
): { events: StructuredRunEvent[]; nextSeq: number } {
  const at = turn.started_at || turn.finished_at || turn.created_at;
  const savedEvents = turn.turn?.events ?? [];
  const rewritten = savedEvents.map((event): StructuredRunEvent => {
    if (event.kind === itemEvent && event.payload.item && typeof event.payload.item === "object") {
      return {
        ...event,
        run_id: clonedRunId,
        payload: {
          ...event.payload,
          item: {
            ...(event.payload.item as Record<string, unknown>),
            turnId: clonedRunId,
            threadId: targetConversationId,
          },
        },
      };
    }
    return { ...event, run_id: clonedRunId };
  });
  let nextSeq = Math.max(turn.turn?.nextSeq ?? 1, ...rewritten.map((event) => event.seq + 1));
  const alreadyTerminal = rewritten.some(
    (event) => event.kind === "completed" || event.kind === "failed" || event.kind === "canceled",
  );
  if (!alreadyTerminal) {
    const timestamp = turn.finished_at || rewritten.at(-1)?.timestamp || at;
    const kind =
      status === "completed" ? "completed" : status === "canceled" ? "canceled" : "failed";
    rewritten.push({
      run_id: clonedRunId,
      seq: nextSeq,
      kind,
      timestamp,
      payload:
        kind === "failed"
          ? { error: note || "Turn did not finish before copy." }
          : kind === "canceled" && turn.state === "running"
            ? { reason: "Copied while still running in the shared workspace." }
            : {},
    });
    nextSeq += 1;
  }
  return { events: rewritten, nextSeq };
}

/**
 * Converts shared workspace turns into independent local `ConversationTurn[]` snapshots owned
 * solely by the current user, with clean provenance so private continuation has full context.
 */
export function snapshotSharedTurnsForBuild(params: {
  source: SharedCopySource;
  targetConversationId: string;
  targetWorkspaceId: string;
  ownerUserId: string;
}): ConversationTurn[] {
  const { source, targetConversationId, targetWorkspaceId, ownerUserId } = params;
  const visible = source.turns
    .filter(inSharedChat)
    .sort((a, b) => turnTime(a) - turnTime(b) || a.id.localeCompare(b.id));
  const convTag = safeTag(targetConversationId);
  const header = provenanceNote(source);

  return visible.map((turn, index) => {
    const clonedRunId = `copy_${convTag}_${index}_${safeTag(turn.id)}`;
    const senderName = turn.user_id === ownerUserId ? "You" : source.people.nameOf(turn.user_id);
    const rawPrompt = (turn.text || turn.turn?.run.prompt || "").trim();
    const attributed =
      turn.user_id && turn.user_id !== ownerUserId && rawPrompt
        ? `[${senderName}]: ${rawPrompt}`
        : rawPrompt;
    const prompt = index === 0 ? (attributed ? `${header}\n\n${attributed}` : header) : attributed;
    const status = terminalSnapshotStatus(turn);
    const note = turnNote(turn, senderName);
    const { events, nextSeq } = rewriteEventsForSnapshot(
      turn,
      clonedRunId,
      targetConversationId,
      status,
      note,
    );
    const files = turn.attachments?.length
      ? turn.attachments.map(({ name, mime, size }) => ({ name, mime, size }))
      : turn.turn?.run.files;

    return {
      run: {
        ...turn.turn?.run,
        id: clonedRunId,
        owner_user_id: ownerUserId,
        session_id: targetConversationId,
        workspace_id: targetWorkspaceId,
        device_id: undefined,
        prompt,
        ...(files?.length ? { files } : {}),
        created_at: turn.started_at || turn.finished_at || turn.created_at,
        by_itself: undefined,
      },
      events,
      nextSeq,
      status,
    };
  });
}

/**
 * Copies a shared workspace chat into a brand-new PRIVATE personal Build thread on the current
 * user's chosen local checkout or worktree. Never mutates the shared workspace or exposes the
 * private continuation back to the Space.
 */
export async function copySharedChatToBuild(params: {
  account: string;
  scope: string;
  userId: string;
  source: SharedCopySource;
  target: SharedCopyTarget;
}): Promise<SharedCopyResult> {
  const { account, scope, userId, source, target } = params;
  const finalTitle =
    target.title.trim() || defaultSharedCopyTitle(source.chat.title, source.workspace.name);

  let checkoutPath = target.folderPath;
  let worktreeBranch: string | undefined;
  let worktreeMode: BuildCheckoutMode = "local";

  if (target.checkoutMode === "worktree" && target.branch?.trim()) {
    const createdWt = await addRepoWorktree(account, target.folderPath, target.branch.trim(), {
      newBranch: true,
      base: target.baseBranch,
    });
    checkoutPath = createdWt.path;
    worktreeBranch = createdWt.branch?.replace(/^refs\/heads\//, "") || target.branch.trim();
    worktreeMode = "worktree";
  }

  const created = createBuildThread(scope, {
    folderId: target.folderId,
    folderPath: target.folderPath,
    checkoutPath,
    worktreeMode,
    worktreeBranch,
    baseBranch: target.baseBranch,
    title: finalTitle,
    engine: target.engine,
  });

  try {
    const snapshot = snapshotSharedTurnsForBuild({
      source,
      targetConversationId: created.id,
      targetWorkspaceId: created.id,
      ownerUserId: userId || account || "local",
    });

    updateBuildThread(scope, created.id, {
      started: snapshot.length > 0,
      customTitle: true,
      title: finalTitle,
      engine: target.engine,
      checkoutPath,
      worktreeMode,
      worktreeBranch,
    });

    if (snapshot.length > 0) {
      useWorkspaceStructuredSessionStore.getState().showSaved(created.id, snapshot);
      if (savedConversations.available() && account) {
        await savedConversations.save(
          account,
          {
            id: created.id,
            workspaceId: created.id,
            engineId: target.engine,
            title: finalTitle,
            folder: checkoutPath,
          },
          snapshot,
        );
        uploadSoon();
      }
    }

    const remoteHostId = parseRemoteFolder(checkoutPath)?.hostId;
    registerNewChat({
      account,
      sessionId: created.id,
      workspaceId: created.id,
      workspaceName: target.folderName,
      checkout: worktreeBranch,
      agentName: finalTitle,
      engine: target.engine,
      device: remoteHostId ? { id: remoteHostId, name: hostLabel(remoteHostId) } : undefined,
      working: false,
    });

    return {
      thread: {
        ...created,
        started: snapshot.length > 0,
        customTitle: true,
        title: finalTitle,
        engine: target.engine,
        checkoutPath,
        worktreeMode,
        worktreeBranch,
      },
      path: buildThreadPath(created.id),
      copiedTurns: snapshot.length,
    };
  } catch (cause) {
    removeBuildThread(scope, created.id);
    throw cause;
  }
}
