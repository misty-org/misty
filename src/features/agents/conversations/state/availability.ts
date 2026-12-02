import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { agentAccountId } from "@/features/agents/personal/agent_account";

export async function assertMistyAvailable(
  accountId: string,
  _legacySpaceId?: string,
): Promise<void> {
  const generation = readAPISessionGeneration();
  if (isAPISessionTransitioning() || readAPISessionGeneration() !== generation)
    throw new Error("The Misty account changed. Open Misty again.");
  if (agentAccountId() !== accountId)
    throw new Error("The Misty account changed. Open Misty again.");
}
