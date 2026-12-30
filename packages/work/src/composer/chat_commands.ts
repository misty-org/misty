/** What a person can tell a chat with a command that is their whole message. */
export type ChatCommand =
  | { name: "rename"; title: string }
  | { name: "pr"; more: string }
  | { name: "compact" | "retry" | "stop" | "call" }
  | { name: "swarm" | "role" | "autobuild" | "debate" }
  | { name: "goal"; goal: GoalCommand }
  | { name: "loop"; loop: LoopCommand };

export type GoalCommand =
  | { kind: "open" }
  | { kind: "pause" }
  | { kind: "resume" }
  | { kind: "clear" }
  | { kind: "set"; objective: string };

export type LoopCommand =
  | { kind: "open"; prompt: string }
  | { kind: "stop" }
  | { kind: "start"; prompt: string; everyMinutes: number | null };

/** The shortest and longest time between two repeats. */
export const loopMinutes = { least: 1, most: 7 * 24 * 60 };

const minutesIn = { m: 1, h: 60, d: 24 * 60 } as const;

// "10m check the deploy" and "every 2 hours check the deploy".
const everyPattern =
  /^(?:every\s+)?(\d{1,5})\s*(m|h|d|min|mins|minutes?|hrs?|hours?|days?)(?=\s|$)\s*/i;

function goalCommand(words: string): GoalCommand {
  if (!words) return { kind: "open" };
  switch (words.toLowerCase()) {
    case "pause":
      return { kind: "pause" };
    case "resume":
    case "continue":
      return { kind: "resume" };
    case "clear":
    case "off":
    case "stop":
      return { kind: "clear" };
    default:
      return { kind: "set", objective: words };
  }
}

function loopCommand(words: string): LoopCommand {
  if (!words) return { kind: "open", prompt: "" };
  if (/^(stop|off|clear)$/i.test(words)) return { kind: "stop" };
  const every = everyPattern.exec(words);
  if (!every) return { kind: "start", prompt: words, everyMinutes: null };
  const unit = every[2]![0]!.toLowerCase() as keyof typeof minutesIn;
  const asked = Number(every[1]) * minutesIn[unit];
  const prompt = words.slice(every[0].length).trim();
  if (!prompt) return { kind: "open", prompt: "" };
  return {
    kind: "start",
    prompt,
    everyMinutes: Math.min(loopMinutes.most, Math.max(loopMinutes.least, asked)),
  };
}

/** Reads a command, or nothing when the message is for the agent. */
export function parseChatCommand(text: string): ChatCommand | null {
  const trimmed = text.trim();
  // A prompt that is already written becomes the goal when "/goal" is added after it.
  const written = /^([^/][\s\S]*)\s\/goal$/i.exec(trimmed);
  if (written) return { name: "goal", goal: { kind: "set", objective: written[1]!.trim() } };
  const match =
    /^\/(rename|compact|retry|stop|pr|goal|loop|swarm|role|autobuild|debate|call)(?:\s+([\s\S]*))?$/i.exec(
      trimmed,
    );
  if (!match) return null;
  const name = match[1]!.toLowerCase() as ChatCommand["name"];
  const words = (match[2] ?? "").trim();
  switch (name) {
    case "rename":
      return { name, title: words.replace(/\s+/g, " ") };
    case "pr":
      return { name, more: words };
    case "goal":
      return { name, goal: goalCommand(words) };
    case "loop":
      return { name, loop: loopCommand(words) };
    default:
      // "/stop using tabs" is a sentence for the agent, and "/debate <question>" starts one right away.
      return words ? null : { name };
  }
}

/** "every 10 minutes", or how the agent paces itself. */
export function loopPace(everyMinutes: number | null): string {
  if (everyMinutes === null) return "when the agent is ready";
  const [count, unit] =
    everyMinutes % minutesIn.d === 0
      ? [everyMinutes / minutesIn.d, "day"]
      : everyMinutes % minutesIn.h === 0
        ? [everyMinutes / minutesIn.h, "hour"]
        : [everyMinutes, "minute"];
  return count === 1 ? `every ${unit}` : `every ${count} ${unit}s`;
}

/** What `/pr` asks. It never touches the main branch or overwrites what was pushed. */
export function pullRequestPrompt(more: string): string {
  return [
    "Open a pull request for the work in this folder.",
    "1. Look at what changed, and commit only what belongs to this work, with clear messages.",
    "2. If this is the main branch, make a new branch first. Never push to the main branch.",
    "3. Push the branch under its own name, and never force a push.",
    "4. If the branch already has an open pull request, update that one.",
    "5. Write a short title, and say what changed, why, and how it was checked.",
    "6. Give me the link. If you can't push or sign in, stop and say what is missing.",
    ...(more ? ["", more] : []),
  ].join("\n");
}
