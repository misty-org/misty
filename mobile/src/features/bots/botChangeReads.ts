import { readBotChange, type BotChangeWithPatch } from "@misty/agent-kit/bots/botChange";
import { splitPatch } from "@misty/core/project/gitPatch";
import { useLoaded } from "@/state/loaded";

const reads = new Map<string, Promise<BotChangeWithPatch>>();
const seen = new Map<string, BotChangeWithPatch>();

/** Reads the change once for all of its files. */
function read(deviceId: string, runId: string) {
  const known = reads.get(runId);
  if (known) return known;
  const asked = readBotChange(deviceId, runId);
  // A whole change can be large, so only the last one is kept.
  reads.clear();
  reads.set(runId, asked);
  seen.clear();
  asked.then(
    (answer) => {
      if (reads.get(runId) === asked) seen.set(runId, answer);
    },
    () => reads.delete(runId),
  );
  return asked;
}

export const forgetBotChanges = () => {
  reads.clear();
  seen.clear();
};

/** The change as the person last saw it on this phone, when that is newer than the job's report. */
export const seenBotChange = (runId: string) => seen.get(runId);

/** Reads the change anew, for a copy that changed after it was read. */
export function readBotChangeAgain(deviceId: string, runId: string) {
  forgetBotChanges();
  return read(deviceId, runId);
}

/** One file of what a job changed in its own copy of a project, read from its computer. */
export function useChangedFile(deviceId: string | undefined, runId: string, path: string) {
  const { answer, problem, reload } = useLoaded(deviceId ? `${deviceId} ${runId}` : "", () => read(deviceId!, runId));
  const file = answer && splitPatch(answer.patch).find((item) => item.path === path);
  return { file, loaded: Boolean(answer), cut: Boolean(answer?.patch_cut), problem, reload };
}
