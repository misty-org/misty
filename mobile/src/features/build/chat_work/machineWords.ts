import type { MachineSize, MachineState, RunPlace } from "@misty/agent-kit/build/machines";
import { formatBytes } from "@misty/core/files/fileKinds";
import type { ItemTone } from "@misty-ui/mobile";

export const placeName: Record<RunPlace, string> = {
  folder: "This folder",
  worktree: "A worktree",
  machine: "Its own computer",
};

/** Said before someone picks its own computer. */
export const OWN_COMPUTER_LINE =
  "Commands run in a small, separate Linux computer. The agent’s sign-in stays outside it, and files are copied in and out.";

export const sizeName: Record<MachineSize, string> = {
  small: "Small",
  medium: "Medium",
  large: "Large",
  extra_large: "Extra large",
};

/** What a chat's own computer does now, and what more there is to know, such as why it waits. */
export function stageWords(state: MachineState): {
  title: string;
  line: string;
  short: string;
  tone?: ItemTone;
} {
  const { reason } = state;
  switch (state.stage) {
    case "getting":
      return {
        title: "Downloading its computer",
        short: "Downloading",
        tone: "blue",
        line: state.download_bytes
          ? `${formatBytes(state.got_bytes)} of ${formatBytes(state.download_bytes)}`
          : reason,
      };
    case "queued":
      return {
        title: "Waiting to start",
        short: "Waiting",
        tone: "amber",
        line:
          reason ||
          `${state.running} of ${state.most_running} computers are on. It starts when one is free.`,
      };
    case "starting":
      return { title: "Its computer is starting", short: "Starting", tone: "blue", line: reason };
    case "setting_up":
      return {
        title: "Setup is running",
        short: "Setting up",
        tone: "blue",
        line: reason || "The agent can already read the code.",
      };
    case "running":
      return state.setting_up
        ? {
            title: "Setup is running",
            short: "Setting up",
            tone: "blue",
            line: "The agent can already read the code.",
          }
        : { title: "Its computer is on", short: "On", tone: "green", line: reason };
    case "sleeping":
      return {
        title: "Its computer is asleep",
        short: "Asleep",
        line: reason || "Every file is kept. It wakes with the next message.",
      };
    case "stopped":
      return {
        title: "Its computer is off",
        short: "Off",
        line: reason || "It starts with the next message.",
      };
    case "failed":
      return {
        title: "Its computer couldn’t start",
        short: "Couldn’t start",
        tone: "red",
        line: reason || "Try again, or pick a smaller size on the computer.",
      };
    case "none":
      return {
        title: "It gets its own computer",
        short: "Not started",
        line: reason || "It starts with the first message.",
      };
  }
}
