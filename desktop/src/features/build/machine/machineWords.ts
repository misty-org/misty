import type { StateMarkKind } from "@misty-ui/desktop";
import type { MachineSize, MachineSizeInfo, MachineState } from "@misty/agent-kit/build/machines";
import { formatBytes } from "@shared/lib/format";

/** Said before someone picks its own computer, wherever that can be picked. */
export const OWN_COMPUTER_LINE =
  "Commands run in a small, separate Linux computer. The agent’s sign-in stays outside it, and files are copied in and out.";

export const sizeName: Record<MachineSize, string> = {
  small: "Small",
  medium: "Medium",
  large: "Large",
  extra_large: "Extra large",
};

export const mebibytes = (value: number) => formatBytes(value * 1024 * 1024);

export const sizeWords = (info: MachineSizeInfo) =>
  `${sizeName[info.size]}, ${info.cpus} CPUs, ${mebibytes(info.memory_mib)} of memory`;

export const TOO_BIG = "There isn’t enough free memory or disk for it";

/** The background program counts in seconds, and a window in milliseconds. */
export const toMillis = (at: number) => (at < 1e12 ? at * 1000 : at);

export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

export const downloadShare = (state: MachineState) =>
  state.download_bytes ? Math.min(1, state.got_bytes / state.download_bytes) : 0;

export interface MachineStageWords {
  mark: StateMarkKind | null;
  title: string;
  /** What more there is to know, such as why it waits. */
  line: string;
}

export function stageWords(state: MachineState): MachineStageWords {
  const { reason } = state;
  switch (state.stage) {
    case "getting":
      return {
        mark: "working",
        title: "Downloading its computer",
        line: state.download_bytes
          ? `${formatBytes(state.got_bytes)} of ${formatBytes(state.download_bytes)}`
          : reason,
      };
    case "queued":
      return {
        mark: "waiting",
        title: "Waiting to start",
        line:
          reason ||
          `${state.running} of ${state.most_running} computers are on. It starts when one is free.`,
      };
    case "starting":
      return { mark: "working", title: "Its computer is starting", line: reason };
    case "setting_up":
      return {
        mark: "working",
        title: "Setup is running",
        line: reason || "The agent can already read the code.",
      };
    case "running":
      return state.setting_up
        ? {
            mark: "working",
            title: "Setup is running",
            line: "The agent can already read the code.",
          }
        : { mark: "online", title: "Its computer is on", line: reason };
    case "sleeping":
      return {
        mark: null,
        title: "Its computer is asleep",
        line: reason || "Every file is kept. It wakes with the next message.",
      };
    case "stopped":
      return {
        mark: null,
        title: "Its computer is off",
        line: reason || "It starts with the next message.",
      };
    case "failed":
      return {
        mark: "failed",
        title: "Its computer couldn’t start",
        line: reason || "Try again, or pick a smaller size.",
      };
    case "none":
      return {
        mark: null,
        title: "It gets its own computer",
        line: reason || "It starts with the first message.",
      };
  }
}
