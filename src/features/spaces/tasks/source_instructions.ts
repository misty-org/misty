// Only device-wide presentation defaults may live in app.git. Never put
// user-written text into the device-wide settings document or Space API.
import { useUserStore } from "@/features/account/core";
import { useProfileWindowStore } from "@/features/app-windows";
import { mutateState, readDeviceState } from "@/features/settings";

export type InstructionKind = "writing" | "guide";
type Instructions = Partial<Record<InstructionKind, string>>;
export const maxInstructions = 1500;

export function useInstructionScope() {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  return account && profile
    ? "git-instructions.v1:" + JSON.stringify([account, profile])
    : undefined;
}

function value(state: Instructions | null, kind: InstructionKind) {
  const text = state?.[kind];
  if (text === undefined) return "";
  if (typeof text !== "string" || text.length > maxInstructions)
    throw Error("Invalid instructions");
  return text;
}

export async function readInstructions(scope: string, kind: InstructionKind) {
  return value((await readDeviceState<Instructions>(scope)).state, kind);
}

export async function saveInstructions(
  scope: string,
  kind: InstructionKind,
  previous: string,
  next: string,
) {
  if (next.length > maxInstructions) throw Error("Instructions too long");
  await mutateState<Instructions>(
    scope,
    () => ({}),
    (current) => {
      if (value(current, kind) !== previous) throw Error("Instructions changed in another window.");
      return { ...current, [kind]: next };
    },
  );
}
