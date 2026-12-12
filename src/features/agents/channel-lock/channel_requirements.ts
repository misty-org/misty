import type { EngineSetupState } from "@/features/agents/engines/engine_readiness";

export type ChannelPlatform = "desktop" | "phone";

export interface ChannelLockInput {
  engine: string;
  engineState: EngineSetupState;
  projectMember?: boolean;
  projectName?: string;
}

export type ChannelLockReason =
  | { kind: "project"; engine: string; project: string }
  | { kind: "engine-get"; engine: string }
  | { kind: "engine-sign-in"; engine: string }
  | { kind: "phone"; engine: string };

type ChannelRequirement = (
  input: ChannelLockInput,
  platform: ChannelPlatform,
) => ChannelLockReason | null;

const projectRequirement: ChannelRequirement = (input) => {
  if (input.projectMember !== false) return null;
  return { kind: "project", engine: input.engine, project: input.projectName?.trim() ?? "" };
};

const engineRequirement: ChannelRequirement = (input, platform) => {
  if (platform === "phone") return { kind: "phone", engine: input.engine };
  if (!input.engine) return null;
  if (input.engineState === "get") return { kind: "engine-get", engine: input.engine };
  if (input.engineState === "sign-in") return { kind: "engine-sign-in", engine: input.engine };
  return null;
};

export const channelRequirements: readonly ChannelRequirement[] = [
  projectRequirement,
  engineRequirement,
];

export function channelLock(
  input: ChannelLockInput,
  platform: ChannelPlatform = "desktop",
): ChannelLockReason | null {
  for (const requirement of channelRequirements) {
    const reason = requirement(input, platform);
    if (reason) return reason;
  }
  return null;
}

export function channelLockMarks(reason: ChannelLockReason): string[] {
  if (reason.kind === "project" || !reason.engine) return ["misty"];
  return ["misty", `engine:${reason.engine}`];
}

export function channelLockTitle(reason: ChannelLockReason, engineName: string): string {
  if (reason.kind === "project")
    return reason.project
      ? `You need to be added to ${reason.project} to use this channel`
      : "You need to be added to this agent's Project to use this channel";
  if (reason.kind === "engine-get") return `Install ${engineName} to use this channel`;
  if (reason.kind === "engine-sign-in")
    return `You must sign in to ${engineName} to use this channel`;
  if (!engineName) return "Send to a computer to use this channel";
  return `Send to a computer with ${engineName} to use this channel`;
}
