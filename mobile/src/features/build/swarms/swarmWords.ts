import {
  COORDINATOR,
  type SwarmBrief,
  type SwarmPart,
  type SwarmPartState,
} from "@misty/agent-kit/build/swarms";
import { formatTokens } from "@misty/agent-kit/conversation/chatUsage";
import type { RunState } from "@misty-ui/mobile";
import { atText } from "@/features/automations/automationWords";
import { millis } from "@/state/buildFollow";

export const whenText = (at: number) => atText(millis(at));

const tokensLine = (used: number, limit: number | null) =>
  limit !== null
    ? `${formatTokens(used)} of ${formatTokens(limit)} tokens`
    : used
      ? `${formatTokens(used)} tokens`
      : "";

export function swarmState({ state, at_limit: atLimit, working, parts }: SwarmBrief) {
  if (state === "running") return working ? `${working} working` : parts ? "Running" : "Planning";
  if (state === "paused") return atLimit ? "At its token limit" : "Paused";
  return state === "stopped" ? "Stopped" : state === "finished" ? "Finished" : "Taken apart";
}

/** How a swarm stands, in one line. */
export const swarmLine = (swarm: SwarmBrief) =>
  [
    swarm.needs_you
      ? swarm.needs_you === 1
        ? "1 thing waits for you"
        : `${swarm.needs_you} things wait for you`
      : "",
    swarmState(swarm),
    swarm.parts ? `${swarm.done} of ${swarm.parts} done` : "",
    tokensLine(swarm.tokens, swarm.token_limit),
  ]
    .filter(Boolean)
    .join(", ");

export const swarmMark = (swarm: SwarmBrief): RunState =>
  swarm.needs_you
    ? "waiting"
    : swarm.state === "running"
      ? "working"
      : swarm.state === "finished"
        ? "done"
        : "idle";

const marks: Partial<Record<SwarmPartState, RunState>> = {
  preparing: "working",
  working: "working",
  resting: "working",
  asking: "waiting",
  held: "waiting",
  done: "done",
  blocked: "failed",
  failed: "failed",
};
export const partMark = ({ state }: SwarmPart): RunState => marks[state] ?? "idle";

const words: Record<SwarmPartState, string> = {
  waiting: "Waits for its turn",
  queued: "In line",
  preparing: "Getting ready",
  working: "Working",
  asking: "Waits for an answer",
  resting: "Goes on by itself",
  held: "On hold",
  done: "Done",
  blocked: "Can’t go on",
  failed: "Failed",
  stopped: "Stopped",
  idle: "Nothing to do yet",
};

/** Where one chat of the swarm stands, and what it waits for. */
export function partWords(part: SwarmPart, plan: readonly SwarmPart[]) {
  let how = words[part.state];
  if (part.state === "waiting") {
    const names = part.depends_on.flatMap((id) =>
      plan
        .filter(
          (other) =>
            other.id === id && !(other.state === "done" && (other.joined || !other.branch)),
        )
        .map((other) => other.title),
    );
    if (names.length) how = `Waits for ${names.join(", ")}`;
  } else if (part.state === "done" && part.branch && !part.joined) how = "Done, being joined";
  return [
    how,
    part.why.replace(/[.\s]+$/, ""),
    part.retry_at ? `Tries again at ${whenText(part.retry_at)}` : "",
  ]
    .filter(Boolean)
    .join(". ");
}

export const partTitle = (id: string, plan: readonly SwarmPart[]) =>
  id === COORDINATOR ? "Coordinator" : (plan.find((part) => part.id === id)?.title ?? id);

/** It has nothing more to do, so it can be started again and not stopped. */
export const partIsOver = ({ state }: SwarmPart) =>
  state === "done" || state === "blocked" || state === "failed" || state === "stopped";
