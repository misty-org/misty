import type { ProofCheck, ProofPicture, ProofState } from "@misty/agent-kit/build/proof";
import { agoText } from "@misty/core/files/fileKinds";
import { tookText } from "@misty/agent-kit/progress/stepView";
import type { ItemTone } from "@misty-ui/mobile";
import { millis } from "@/state/buildFollow";

const states: Record<ProofState, { label: string; tone?: ItemTone }> = {
  running: { label: "Running", tone: "blue" },
  passed: { label: "Passed", tone: "green" },
  failed: { label: "Failed", tone: "red" },
  timed_out: { label: "Took too long", tone: "red" },
  stopped: { label: "Stopped" },
};

/** Said wherever something shows the code as it was before. */
export const STALE = "The code changed since";

/** How a check stands. One that passed on older code isn't green any more. */
export function checkBadge({ state, stale }: ProofCheck): { label: string; tone?: ItemTone } {
  if (stale && state === "passed") return { label: "Passed before", tone: "amber" };
  return states[state];
}

export const checkLine = (check: ProofCheck) =>
  [
    check.stale ? STALE : undefined,
    check.state === "running" ? undefined : tookText(check.seconds * 1000),
    agoText(millis(check.started_at)),
    check.on_machine ? "On the chat’s own computer" : undefined,
  ]
    .filter(Boolean)
    .join(" · ");

export const pictureLine = ({ kind, stale, added_at }: ProofPicture) =>
  [stale ? STALE : undefined, kind === "video" ? "Recording" : "Picture", agoText(millis(added_at))]
    .filter(Boolean)
    .join(" · ");
