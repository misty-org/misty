// Only device-wide presentation defaults may live in app.git. Never put
// user-written text into the device-wide settings document or Space API.
import { useUserStore } from "@features/account/core";
import { useProfileWindowStore } from "@app/windows";
import { mutateState, readDeviceState } from "@features/settings";
import { readSourceControl } from "@features/settings/sourceControl";
import {
  noInstructions,
  sourcePrompt,
  type DraftContext,
  type WritingStyle,
} from "@misty/core/git/sourceDrafts";

export type InstructionKind = "writing" | "guide";
type Instructions = Partial<Record<InstructionKind, string>>;
export const maxInstructions = 1500;

const instructionScope = (account: string, profile: string) =>
  "git-instructions.v1:" + JSON.stringify([account, profile]);

export function useInstructionScope() {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  return account && profile ? instructionScope(account, profile) : undefined;
}

/** The same, read once. Undefined while nobody is signed in. */
export function currentInstructionScope() {
  const { me, accountId } = useUserStore.getState();
  const account = me?.id || accountId;
  const profile = useProfileWindowStore.getState().profile.id;
  return account && profile ? instructionScope(account, profile) : undefined;
}

function value(state: Instructions | null, kind: InstructionKind) {
  const text = state?.[kind];
  if (text === undefined) return "";
  if (typeof text !== "string" || text.length > maxInstructions)
    throw Error("Invalid instructions");
  return text;
}

/** What an agent is asked to write or explain, the way this computer's owner wants it. */
export async function preparedPrompt(
  scope: string,
  settings: WritingStyle,
  context: DraftContext,
): Promise<string> {
  const custom = settings.style === "custom";
  const instructions =
    context.kind === "guide"
      ? await readInstructions(scope, "guide")
      : custom
        ? await readInstructions(scope, "writing")
        : "";
  if (context.kind !== "guide" && custom && !instructions) throw Error(noInstructions);
  return sourcePrompt(context, settings, instructions);
}

/** The same for one of the owner's other devices, which has none of these settings. */
export const promptForDevice = async (account: string, context: DraftContext) =>
  preparedPrompt(
    instructionScope(account, useProfileWindowStore.getState().profile.id),
    readSourceControl(),
    context,
  );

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
