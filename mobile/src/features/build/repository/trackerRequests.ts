import type { TrackerRequests } from "@misty/core/git/trackerRequests";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { useStore } from "@/state/store";

/** Asks a computer about Linear or Jira, through the sign-in it has. */
export async function askTracker<Op extends keyof TrackerRequests>(computerId: string, op: Op, args: TrackerRequests[Op]["args"]): Promise<TrackerRequests[Op]["answer"]> {
  const old = () => new Error(`Update Misty on ${useStore.getState().computers.find((computer) => computer.id === computerId)?.name ?? "that computer"} to do this.`);
  const answer = (await askApp(computerId, op, args as never).catch((error: unknown) => {
    // An older Misty takes it for a repository's issue. No workspace is named here, so only that one can miss it.
    throw error instanceof Error && error.message.endsWith("have this workspace anymore.") ? old() : error;
  })) as unknown as TrackerRequests[Op]["answer"];
  if (!answer || !("tracker" in answer)) throw old();
  return answer;
}
