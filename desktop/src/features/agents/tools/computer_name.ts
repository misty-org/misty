import { agentsDeviceSnapshot } from "@/features/agents/personal/use_agents_store";

export async function computerName(): Promise<string> {
  const snapshot = await agentsDeviceSnapshot().catch(() => null);
  return snapshot?.device?.displayName?.trim() || "That device";
}
