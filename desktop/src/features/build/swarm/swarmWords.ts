import type { StateMarkKind } from "@misty-ui/desktop";
import { formatTokens } from "@misty/agent-kit/conversation/chatUsage";
import { COORDINATOR, type SwarmBrief, type SwarmPart } from "@misty/agent-kit/build/swarms";

const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const day = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  hour: "numeric",
  minute: "2-digit",
});

/** "14:05", or with its day when that isn't today. */
export function timeWords(at: number): string {
  // The background program counts in seconds, and a window in milliseconds.
  const date = new Date(at < 1e12 ? at * 1000 : at);
  return (date.toDateString() === new Date().toDateString() ? clock : day).format(date);
}

export const counted = (count: number, one: string, more = `${one}s`) =>
  `${count} ${count === 1 ? one : more}`;

export function swarmMark(swarm: SwarmBrief): StateMarkKind | null {
  if (swarm.needs_you > 0) return "waiting";
  if (swarm.state === "running") return "working";
  if (swarm.state === "finished") return "done";
  return null;
}

function stateWords(swarm: SwarmBrief): string {
  switch (swarm.state) {
    case "running":
      return swarm.working ? `${swarm.working} working` : swarm.parts ? "" : "Planning";
    case "paused":
      return swarm.at_limit ? "At its token limit" : "Paused";
    case "stopped":
      return "Stopped";
    case "finished":
      return "Finished";
    case "apart":
      return "Taken apart";
  }
}

/** How a swarm stands, in one line. `now` takes the place of the words for its state. */
export function swarmLine(swarm: SwarmBrief, now?: string): string {
  const done = swarm.parts ? `${swarm.done} of ${swarm.parts} done` : "";
  const facts = [now ?? stateWords(swarm), done, tokensLine(swarm.tokens, swarm.token_limit)];
  return facts.filter(Boolean).join(", ");
}

export const tokensLine = (used: number, limit: number | null) =>
  limit === null
    ? used
      ? `${formatTokens(used)} tokens`
      : ""
    : `${formatTokens(used)} of ${formatTokens(limit)} tokens`;

export function partMark(part: SwarmPart): StateMarkKind | null {
  switch (part.state) {
    case "preparing":
    case "working":
    case "resting":
      return "working";
    case "asking":
    case "held":
      return "waiting";
    case "done":
      return "done";
    case "blocked":
    case "failed":
      return "failed";
    default:
      return null;
  }
}

/** Where one chat of the swarm stands, and what it waits for. */
export function partWords(part: SwarmPart, plan: readonly SwarmPart[]): string {
  const words = ((): string => {
    switch (part.state) {
      case "waiting": {
        const names = part.depends_on
          .map((id) => plan.find((other) => other.id === id))
          .filter((other) => other && !(other.state === "done" && (other.joined || !other.branch)))
          .map((other) => other!.title);
        return names.length ? `Waits for ${names.join(", ")}` : "Waits for its turn";
      }
      case "queued":
        return "In line";
      case "preparing":
        return "Getting ready";
      case "working":
        return "Working";
      case "asking":
        return "Waits for an answer";
      case "resting":
        return "Goes on by itself";
      case "held":
        return "On hold";
      case "done":
        return part.branch && !part.joined ? "Done, being joined" : "Done";
      case "blocked":
        return "Can’t go on";
      case "failed":
        return "Failed";
      case "stopped":
        return "Stopped";
      case "idle":
        return "Nothing to do yet";
    }
  })();
  const again = part.retry_at ? `Tries again at ${timeWords(part.retry_at)}` : "";
  return [words, part.why.replace(/[.\s]+$/, ""), again].filter(Boolean).join(". ");
}

export const partTitle = (id: string, plan: readonly SwarmPart[]) =>
  id === COORDINATOR ? "Coordinator" : (plan.find((part) => part.id === id)?.title ?? id);
