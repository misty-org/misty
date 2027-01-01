import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import type { BotCardSpec } from "./botCardTypes";
import { startingBotCard } from "./botCardWords";

/** Making a Bot is a chat with at most these questions. The last one is asked only when there is a choice. */
export type BotSetupStep = "job" | "name" | "manner" | "computer";

export interface BotSetupAnswers {
  job: string;
  name: string;
  manner: string;
  device_id: string;
}

export const botSetupQuestions: Record<BotSetupStep, string> = {
  job: "What should this Bot do for you?",
  name: "What should I call it?",
  manner: "How should it talk to you?",
  computer: "Which computer should it live on? One that stays on works best.",
};

export const botManners: readonly { label: string; description: string; value: string }[] = [
  {
    label: "Short and plain",
    description: "The answer first, in few words",
    value: "Short and plain. The answer first, in few words.",
  },
  {
    label: "Friendly",
    description: "Warm, like a good colleague",
    value: "Friendly and warm, like a good colleague.",
  },
  {
    label: "Thorough",
    description: "Every step, with its reasons",
    value: "Thorough. Explain each step and its reasons.",
  },
];

const names = [
  "Scout",
  "Juno",
  "Pip",
  "Otto",
  "Mabel",
  "Finch",
  "Nova",
  "Clover",
  "Milo",
  "Wren",
  "Basil",
  "Hazel",
  "Ziggy",
  "Olive",
  "Remy",
  "Tilly",
];

const namesByJob: readonly [RegExp, string][] = [
  [/\b(test|bug|fix|code|build|deploy|repo|pull request)/i, "Patch"],
  [/\b(review|check|proof)/i, "Hawk"],
  [/\b(news|research|read|find|search|watch|monitor|price)/i, "Scout"],
  [/\b(write|draft|blog|post|edit|summar)/i, "Quill"],
  [/\b(plan|calendar|schedule|remind|meeting|task)/i, "Dot"],
  [/\b(money|budget|invoice|expense|finance)/i, "Penny"],
  [/\b(mail|email|inbox|reply|customer|support)/i, "Posty"],
];

/** Three names to pick from: one that fits the job when there is one, none that another Bot has. */
export function suggestBotNames(job: string, taken: readonly string[]): string[] {
  const used = new Set(taken.map((name) => name.trim().toLowerCase()));
  const free = (name: string) => !used.has(name.toLowerCase());
  const fitting = namesByJob.filter(([words]) => words.test(job)).map(([, name]) => name);
  const seed = [...job].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) >>> 0, 7);
  const rest = names.map((_, at) => names[(seed + at) % names.length]!);
  return [...new Set([...fitting, ...rest])].filter(free).slice(0, 3);
}

/** The agent programs a Bot can run on, in the order they are tried. */
export const botEngines = ["claude", "codex"] as const;

export const engineOn = (computer: TrustedDeviceRecord): string | undefined =>
  botEngines.find((engine) => {
    const state = computer.capabilities.providers[engine];
    return state?.installed && state.signed_in;
  });

/** Computers a Bot can live on: confirmed, and signed in to an agent. The main one first, then this one. */
export function computersForBots(
  devices: readonly TrustedDeviceRecord[],
  currentDeviceId: string | null,
): TrustedDeviceRecord[] {
  const rank = (device: TrustedDeviceRecord) =>
    device.main ? 0 : device.device_id === currentDeviceId ? 1 : 2;
  return devices
    .filter(
      (device) =>
        !device.revoked_at &&
        device.confirmed_at &&
        ["macos", "windows", "linux"].includes(device.platform) &&
        engineOn(device),
    )
    .sort((a, b) => rank(a) - rank(b));
}

export const setupSteps = (computers: number): BotSetupStep[] =>
  computers > 1 ? ["job", "name", "manner", "computer"] : ["job", "name", "manner"];

/** A new Bot's first card: Full access. It asks for a folder, commands or a sign-in the first time it needs one. */
export const firstBotCard = (
  answers: Pick<BotSetupAnswers, "job" | "manner" | "device_id">,
  engine: string,
): BotCardSpec => ({
  ...startingBotCard,
  job: answers.job.trim(),
  ...(answers.manner.trim() ? { manner: answers.manner.trim() } : {}),
  provider: engine,
  default_device_id: answers.device_id,
});

/** The Bot that is there when a person joins. It answers anything, and shares a big job out to the others. */
export const leadBot = {
  name: "Misty",
  job: "Help with anything I ask. When a job fits another of my Bots better, give it to that Bot and tell me what came of it. When none fits, suggest a new Bot for it.",
  manner: botManners[0]!.value,
} as const;
