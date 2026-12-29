import { useEffect, useMemo, useState } from "react";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { shortAgo } from "@/features/agents";
import {
  serverSession,
  useServerConversations,
  useSessionRegistry,
  type AgentSession,
} from "@/features/sessions";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import type { ChatToShare, SetupStep, SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { sharedWorkspacesAPI } from "./shared_api";
import { nativeProblem, sharedHere, type ShareSuggestion } from "./shared_native";
import { keepSharedWorkspace } from "./use_shared_workspaces";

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

/** This person's own chats in a workspace, the ones used last first. */
export function useShareableChats(account: string, workspaceId: string | undefined) {
  const here = useSessionRegistry((state) => state.sessionsById);
  const saved = useServerConversations((state) => (state.account === account ? state.byId : null));
  const [now] = useState(() => Date.now());
  return useMemo(() => {
    if (!workspaceId) return [];
    const others = Object.values(saved ?? {})
      .filter((row) => !here[row.id])
      .map((row) => serverSession(account, row));
    return [...Object.values(here), ...others]
      .filter((session) => session.workspaceId === workspaceId && !session.archived)
      .sort((a, b) => b.lastActivityAt - a.lastActivityAt)
      .map((session) => chatOf(session, now));
  }, [account, here, now, saved, workspaceId]);
}

/** Makes the shared workspace, with a copy of the chats that were picked. */
export async function createSharedWorkspace({
  account,
  spaceId,
  chats,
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
  chats: readonly ShareableChat[];
}): Promise<SharedWorkspace> {
  const copies: ChatToShare[] = [];
  for (const chat of chats) {
    const copy = await sharedHere.exportChat(account, chat.id).catch((error: unknown) => {
      throw new Error(`“${chat.title}” couldn’t be copied. ${nativeProblem(error).line}`);
    });
    copies.push(copy);
  }
  const workspace = await sharedWorkspacesAPI.create(spaceId, {
    ...input,
    id: crypto.randomUUID(),
    chats: copies,
  });
  keepSharedWorkspace(workspace);
  return workspace;
}
