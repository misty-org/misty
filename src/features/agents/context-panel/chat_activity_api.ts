import { useEffect, useMemo } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { useRunEvents } from "@/features/agents/activity/use_run_steps";
import type { FileContent } from "./files/files_api";
import { useFolderRound } from "./folder_synced";

export interface ChatFileChange {
  path: string;
  relative: string;
  before: string | null;
  after: string | null;
  added: number;
  removed: number;
  binary: boolean;
  large: boolean;
  created: boolean;
  deleted: boolean;
}

export interface ChatPlaceChanges {
  kind: "chat" | "lent";
  root: string;
  files: ChatFileChange[];
}

export interface ChatTurnScope {
  n: number;
  runId: string;
  files: number;
}

export interface ChatChanges {
  current: number;
  turns: ChatTurnScope[];
  places: ChatPlaceChanges[];
  workingFile?: { path: string; content?: FileContent };
  large: boolean;
}

export interface ChatOutput {
  path: string;
  absolute: string;
  name: string;
  size: number;
  modifiedMs: number;
  artifact: string | null;
  version: number | null;
}

export const chatActivityAPI = {
  changes: (
    conversationId: string,
    turn?: number,
    workingFile?: { account: string; runId: string; path: string; open: boolean },
  ) =>
    invoke<ChatChanges>("chat_changes", {
      conversationId,
      turn: turn ?? null,
      ...(workingFile && { workingFile }),
    }),
  revert: (conversationId: string, path: string, content: string) =>
    invoke<void>("chat_change_revert", { conversationId, path, content }),
  outputs: (conversationId: string) =>
    invoke<ChatOutput[]>("chat_outputs", {
      account: agentAccountId(),
      conversation: conversationId,
    }),
  addToArtifacts: (spaceId: string, conversationId: string, path: string) =>
    invoke<unknown>("chat_output_upload", {
      account: agentAccountId(),
      spaceId,
      conversation: conversationId,
      path,
    }),
  showFolder: (conversationId: string) =>
    invoke<void>("chat_folder_show", { conversation: conversationId }),
};

export const chatChangesKey = (conversationId: string, turn?: number) =>
  `agents/chat-changes:${conversationId}:${turn ?? "all"}`;

export function useChatChanges(conversationId: string, turn?: number) {
  const changes = useCachedResource(
    conversationId ? chatChangesKey(conversationId, turn) : null,
    () => chatActivityAPI.changes(conversationId, turn),
  );
  useRunEvents(null, () => void changes.reload());
  const round = useFolderRound(conversationId);
  const reload = changes.reload;
  useEffect(() => {
    if (round) void reload();
  }, [round, reload]);
  return changes;
}

export function useChatOutputs(conversationId: string) {
  const outputs = useCachedResource(
    conversationId ? `agents/chat-outputs:${conversationId}` : null,
    () => chatActivityAPI.outputs(conversationId),
  );
  useRunEvents(null, () => void outputs.reload());
  const round = useFolderRound(conversationId);
  const reload = outputs.reload;
  useEffect(() => {
    if (round) void reload();
  }, [round, reload]);
  return outputs;
}

export function useChangeTotals(changes: ChatChanges | undefined) {
  return useMemo(() => {
    let added = 0;
    let removed = 0;
    let files = 0;
    for (const place of changes?.places ?? [])
      for (const file of place.files) {
        added += file.added;
        removed += file.removed;
        files += 1;
      }
    return { added, removed, files };
  }, [changes]);
}
