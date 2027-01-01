import { Refused } from "@misty/agent-kit/host/refused";
import { listen } from "@tauri-apps/api/event";
import { isOfflineError } from "@features/agents/remote-projects";
import { invoke } from "@api/native/invoke";
import type { Owner } from "./openWorkspace";
import { followSharedFolders } from "./sharedFolders";

interface AppRequest {
  op: string;
  args: object;
  /** The device that asks, and the thumbprint of the key it proved it holds. */
  from: string;
  key: string;
}

async function answer(owner: Owner, id: string) {
  const request = await invoke<AppRequest | null>("host_request_take", { id });
  if (!request) return;
  let result: unknown = null;
  let problem: string | null = null;
  let code: string | null = null;
  try {
    // Most days no other device asks for anything, so what answers them loads when one does.
    const { answers, trackerAnswers } = await import("./deviceAnswers");
    // Linear and Jira issues go by the names a repository's own have.
    const known = "tracker" in request.args ? trackerAnswers : answers;
    const answerTo = Object.hasOwn(known, request.op)
      ? (known[request.op as keyof typeof known] as (
          owner: Owner,
          args: object,
        ) => Promise<unknown>)
      : undefined;
    if (!answerTo) throw new Refused("Update Misty on that computer to do this.");
    result = (await answerTo(owner, request.args)) ?? null;
  } catch (error) {
    problem = error instanceof Error ? error.message : String(error);
    if (error instanceof Refused) code = error.code;
    if (isOfflineError(error)) code = "ssh_offline";
  }
  await invoke("host_request_answer", { id, answer: result, problem, code });
}

/** Answers what the owner's other devices ask of this computer's app. The host has checked who asks. */
export function answerDeviceRequests(owner: Owner): () => void {
  const stopSharing = followSharedFolders(owner);
  const listening = listen<{ id: string }>("misty://host-request", ({ payload }) => {
    void answer(owner, payload.id).catch((error: unknown) =>
      console.warn("Another device didn't get its answer.", error),
    );
  });
  return () => {
    stopSharing();
    void listening.then((stop) => stop()).catch(() => undefined);
  };
}
