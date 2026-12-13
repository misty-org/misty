import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { APIRequestError } from "@/api/client";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { threadFolderVersions, type ThreadFolderTarget } from "./thread_folder";
import { threadAPI } from "./thread_api";
import { rememberRow } from "./thread_store";
import type { SessionBody, ThreadPlace } from "./thread_types";

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

export async function versionOf(
  target: ThreadFolderTarget,
  turnNonce: string,
): Promise<number | null> {
  let before: number | undefined;
  for (let page = 0; page < 50; page += 1) {
    const versions = await threadFolderVersions(target, { before, limit: 100 });
    const found = versions.find((item) => item.turn_nonce === turnNonce);
    if (found) return found.version;
    if (versions.length < 100) return null;
    before = versions[versions.length - 1]!.version;
  }
  return null;
}

export async function forgetSharedSession(place: ThreadPlace, connectionId: string) {
  const row = await threadAPI.session(place.spaceId, place.channelId, place.threadId);
  const body: SessionBody = { v: 1, engine: "", sessionId: "", deviceId: "" };
  const version = row.version + 1;
  await threadAPI.putSession(place.spaceId, place.channelId, place.threadId, {
    body,
    version,
    expected: row.version,
    connection_id: connectionId,
  });
  await invoke("engine_chat_clear", { account: agentAccountId(), conversation: place.threadId });
}

export async function pointArtifacts(threadId: string, runIds: string[], forward: boolean) {
  const ids = runIds.filter(Boolean);
  if (!ids.length) return;
  try {
    const moved = await invoke<{ moved: number; elsewhere: string[] }>("thread_turn_artifacts", {
      conversationId: threadId,
      runIds: ids,
      forward,
    });
    if (moved.elsewhere.length)
      notify({ message: "Artifacts from turns run on other computers were left as they are." });
  } catch (error) {
    notify({
      message: `The folder moved, but its artifacts couldn't follow: ${errorText(error)}`,
      tone: "error",
    });
  }
}

export async function storeMove(
  place: ThreadPlace,
  body: {
    client_nonce: string;
    to_turn_nonce: string;
    folder_version: number;
    connection_id: string;
  },
) {
  const store = () => threadAPI.move(place.spaceId, place.channelId, place.threadId, body);
  const stored = await store().catch((error: unknown) => {
    if (error instanceof APIRequestError && error.status < 500) throw error;
    return store();
  });
  await rememberRow(place, stored.message);
}
