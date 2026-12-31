/**
 * Misty's own commands in a chat. They are read by the app's Rust side (`engine/harness.rs`), for every device and before
 * anything reaches an agent. These are its answers.
 */
export type ChatCommand =
  | { name: "rename"; title: string }
  | { name: "retry" | "stop" }
  | { name: "goal"; goal: GoalCommand }
  | { name: "loop"; loop: LoopCommand }
  | { name: "open"; screen: CommandScreen }
  /** The agent is told this instead of what was typed. */
  | { name: "tell"; text: string };

export type CommandScreen = "swarm" | "role" | "autobuild" | "debate" | "call";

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

/** One of Misty's commands, as a menu lists it. */
export interface ListedCommand {
  name: string;
  about: string;
  /** It says nothing without words after it. */
  needsWords: boolean;
  /** `agent` is a command of the agent's own, and `screen` opens something in the desktop app. */
  doneBy: "misty" | "rewritten" | "agent" | "screen";
}

/** Whether a message could be a command, so an ordinary one is sent without asking. */
export const mayBeChatCommand = (text: string) => /^\s*\/[a-z]|\s\/goal\s*$/i.test(text);

const minutesIn = { h: 60, d: 24 * 60 } as const;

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
