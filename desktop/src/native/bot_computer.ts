import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

/** What a Bot's own computer is doing, on this computer. */
export type BotComputerState = {
  available: boolean;
  /** Why this computer can't run one, in words for the owner. */
  reason: string;
  state: "none" | "getting" | "starting" | "running" | "stopped";
  /** The space it takes on the disk. */
  bytes: number;
  got_bytes: number;
  download_bytes: number;
  taken_over: boolean;
};

export type BotComputerPicture = { data: string; type: string; width: number; height: number };

/** What the owner does on the screen after taking over. Points are pixels of the picture. */
export type BotComputerInput =
  | { kind: "click"; x: number; y: number; double?: boolean; right?: boolean }
  | { kind: "drag"; from: [number, number]; to: [number, number] }
  | { kind: "scroll"; x: number; y: number; steps: number }
  | { kind: "text"; text: string }
  | { kind: "key"; key: string };

async function ask<T>(what: string, bot: string, rest: Record<string, unknown> = {}): Promise<T> {
  if (!hasTauriInternals()) throw new Error("A Bot's own computer runs in the Misty app.");
  return JSON.parse(
    await invoke<string>("host_bot_computer", {
      asked: JSON.stringify({ do: what, bot, ...rest }),
    }),
  ) as T;
}

export const botComputerState = (bot: string) => ask<BotComputerState>("state", bot);

/** Gets the system ready ahead of the first job. */
export const prepareBotComputer = (bot: string) => ask<BotComputerState>("prepare", bot);

/** Erases it, with everything on it. */
export const resetBotComputer = (bot: string) => ask<unknown>("reset", bot);

/** The screen as it is now, or nothing while it is off. */
export const botComputerPicture = (bot: string) =>
  ask<{ picture: BotComputerPicture | null }>("frame", bot).then((frame) => frame.picture);

export const takeOverBotComputer = (bot: string, taken: boolean) =>
  ask<unknown>("take_over", bot, { taken });

export const sendToBotComputer = (bot: string, input: BotComputerInput) =>
  ask<unknown>("input", bot, { input });
