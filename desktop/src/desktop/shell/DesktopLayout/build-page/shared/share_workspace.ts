import { useEffect, useMemo, useState } from "react";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { shortAgo } from "@/features/agents";
import {
  serverSession,
  useServerConversations,
  useSessionRegistry,
  type AgentSession,
} from "@/features/sessions";
import { useBuildThreads } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import type {
  AcceptSharedTransferResult,
  CreateSharedTransferInput,
  SharedBatchInviteResult,
  SharedInviteTarget,
  SharedWorkspaceAccess,
  SharedWorkspaceTransfer,
} from "@misty/work/spaces/shared_workspace_access";
import type {
  ChatToShare,
  SetupStep,
  SharedAccessScope,
  SharedWorkspace,
} from "@misty/work/spaces/shared_workspaces";
import { sharedAccessAPI, sharedWorkspacesAPI } from "./shared_api";
import { nativeProblem, sharedHere, type ShareSuggestion } from "./shared_native";
import { keepSharedWorkspace, refreshSharedWorkspaces } from "./use_shared_workspaces";

export interface ShareProblem {
  title: string;
  line: string;
  /** Another project can work where this one can't. */
  final: boolean;
}

/** Why a project can't be shared, before anything was filled in. */
export function shareProblem(error: unknown): ShareProblem {
  const { kind, line } = nativeProblem(error);
  if (kind === "no_remote")
    return {
      title: "This project has no Git remote",
      line: "Everyone gets the project from a remote they can all push to. Add one, such as a repository on GitHub, then try again.",
      final: false,
    };
  if (kind === "not_git")
    return {
      title: "This folder isn’t a Git project",
      line: "A shared workspace needs a Git project with a remote that everyone can push to.",
      final: true,
    };
  return { title: "Misty couldn’t read this project", line, final: false };
}

const elsewhere: ShareProblem = {
  title: "This project is on another computer",
  line: "Open Misty on that computer to share it from there.",
  final: true,
};

/** What Misty would share a folder as: its remote, the branch it would make and the steps it found. */
export function useShareSuggestion(folder: string | undefined) {
  const [attempt, setAttempt] = useState(0);
  const [found, setFound] = useState<{
    key: string;
    suggestion?: ShareSuggestion;
    problem?: ShareProblem;
  }>();
  const remote = Boolean(folder && parseRemoteFolder(folder));
  const key = folder ? `${attempt}:${folder}` : "";
  useEffect(() => {
    if (!folder || remote) return;
    let current = true;
    void sharedHere.suggest(folder).then(
      (suggestion) => current && setFound({ key, suggestion }),
      (error: unknown) => current && setFound({ key, problem: shareProblem(error) }),
    );
    return () => {
      current = false;
    };
  }, [folder, key, remote]);
  const now = found?.key === key ? found : undefined;
  return {
    suggestion: now?.suggestion,
    problem: remote ? elsewhere : now?.problem,
    again: () => setAttempt((count) => count + 1),
  };
}

export interface ShareableChat {
  id: string;
  title: string;
  about: string;
}

const chatOf = (session: AgentSession, now: number): ShareableChat => {
  const engine = engineDisplayName(session.provider);
  const ago = shortAgo(new Date(session.lastActivityAt).toISOString(), now);
  return {
    id: session.sessionId,
    title: session.agentName || engine,
    about: ago === "now" || !ago ? engine : `${engine}, last used ${ago} ago`,
  };
};

/** This person's own chats in a project, the ones used last first. */
export function useShareableChats(account: string, scope: string, workspaceId: string | undefined) {
  const threads = useBuildThreads(scope);
  const here = useSessionRegistry((state) => state.sessionsById);
  const saved = useServerConversations((state) => (state.account === account ? state.byId : null));
  const [now] = useState(() => Date.now());
  return useMemo(() => {
    if (!workspaceId) return [];
    const places = new Set([
      workspaceId,
      ...threads.filter((item) => item.folderId === workspaceId).map((item) => item.id),
    ]);
    const others = Object.values(saved ?? {})
      .filter((row) => !here[row.id])
      .map((row) => serverSession(account, row));
    return [...Object.values(here), ...others]
      .filter((session) => places.has(session.workspaceId) && !session.archived)
      .sort((a, b) => b.lastActivityAt - a.lastActivityAt)
      .map((session) => chatOf(session, now));
  }, [account, here, now, saved, threads, workspaceId]);
}

/** Makes the shared workspace, with a copy of the chats that were picked and optional team scoping. */
export async function createSharedWorkspace({
  account,
  spaceId,
  chats,
  access_scope,
  team_ids,
  ...input
}: {
  account: string;
  spaceId: string;
  name: string;
  repo_url: string;
  base_branch: string;
  branch: string;
  setup: SetupStep[];
  engine_id: string;
  access_scope?: SharedAccessScope;
  team_ids?: readonly string[];
  chats: readonly ShareableChat[];
}): Promise<SharedWorkspace> {
  const copies: ChatToShare[] = [];
  for (const chat of chats) {
    const copy = await sharedHere.exportChat(account, chat.id).catch((error: unknown) => {
      throw new Error(`“${chat.title}” couldn’t be copied. ${nativeProblem(error).line}`);
    });
    copies.push(copy);
  }
  const scoped =
    access_scope === "restricted" || Boolean(team_ids?.length)
      ? {
          access_scope: access_scope ?? ("restricted" as const),
          ...(team_ids?.length ? { team_ids } : {}),
        }
      : {};
  const workspace = await sharedWorkspacesAPI.create(spaceId, {
    ...input,
    ...scoped,
    id: crypto.randomUUID(),
    chats: copies,
  });
  keepSharedWorkspace(workspace);
  return workspace;
}

export const loadSharedAccess = (
  spaceId: string,
  workspaceId: string,
): Promise<SharedWorkspaceAccess> => sharedAccessAPI.getAccess(spaceId, workspaceId);

export async function updateSharedAccessScope(
  spaceId: string,
  workspaceId: string,
  access_scope: SharedAccessScope,
  team_ids?: readonly string[],
): Promise<SharedWorkspaceAccess> {
  const access = await sharedAccessAPI.setScope(spaceId, workspaceId, {
    access_scope,
    ...(team_ids !== undefined ? { team_ids } : {}),
  });
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return access;
}

export async function sendSharedBatchInvites(
  spaceId: string,
  workspaceId: string,
  targets: readonly SharedInviteTarget[],
): Promise<SharedBatchInviteResult> {
  const result = await sharedAccessAPI.batchInvite(spaceId, workspaceId, targets);
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return result;
}

export async function cancelSharedWorkspaceInvite(
  spaceId: string,
  workspaceId: string,
  inviteId: string,
): Promise<SharedWorkspaceAccess> {
  const access = await sharedAccessAPI.cancelInvite(spaceId, workspaceId, inviteId);
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return access;
}

export async function removeSharedAccessMember(
  spaceId: string,
  workspaceId: string,
  memberUserId: string,
): Promise<SharedWorkspaceAccess> {
  const access = await sharedAccessAPI.removeMember(spaceId, workspaceId, memberUserId);
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return access;
}

export async function addSharedAccessTeam(
  spaceId: string,
  workspaceId: string,
  teamId: string,
): Promise<SharedWorkspaceAccess> {
  const access = await sharedAccessAPI.addTeam(spaceId, workspaceId, teamId);
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return access;
}

export async function removeSharedAccessTeam(
  spaceId: string,
  workspaceId: string,
  teamId: string,
): Promise<SharedWorkspaceAccess> {
  const access = await sharedAccessAPI.removeTeam(spaceId, workspaceId, teamId);
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return access;
}

export const loadSpaceSharedTransfers = (spaceId: string): Promise<SharedWorkspaceTransfer[]> =>
  sharedAccessAPI.listSpaceTransfers(spaceId);

export const loadSharedWorkspaceTransfers = (
  spaceId: string,
  workspaceId: string,
): Promise<SharedWorkspaceTransfer[]> =>
  sharedAccessAPI.listWorkspaceTransfers(spaceId, workspaceId);

export const createSharedTransfer = (
  spaceId: string,
  workspaceId: string,
  input: CreateSharedTransferInput,
): Promise<SharedWorkspaceTransfer> => sharedAccessAPI.createTransfer(spaceId, workspaceId, input);

export async function acceptSharedTransfer(
  spaceId: string,
  transferId: string,
): Promise<AcceptSharedTransferResult> {
  const result = await sharedAccessAPI.acceptTransfer(spaceId, transferId);
  if (result.workspace) keepSharedWorkspace(result.workspace);
  void refreshSharedWorkspaces(spaceId).catch(() => undefined);
  return result;
}

export const declineSharedTransfer = (
  spaceId: string,
  transferId: string,
): Promise<SharedWorkspaceTransfer> => sharedAccessAPI.declineTransfer(spaceId, transferId);

export const cancelSharedTransfer = (
  spaceId: string,
  transferId: string,
): Promise<SharedWorkspaceTransfer> => sharedAccessAPI.cancelTransfer(spaceId, transferId);
