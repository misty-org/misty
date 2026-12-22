import { browserAvailable } from "@/shared/platform/os";
import type { AiInvocationDeviceContext } from "@/features/agents/runs/invocations/invocation_types";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { agentsDeviceSnapshot } from "./use_agents_store";
import { ensureAgentDevice } from "./use_agent_device_store";

const workspaceGrantRef = (deviceId: string) => `workspace:${deviceId}`;

const workspaceCapabilities = () =>
  browserAvailable() ? ["browser.session", "browser.run", "shell.run"] : ["shell.run"];

export async function desktopDeviceGrants(): Promise<AiInvocationDeviceContext[]> {
  if (!hasTauriInternals()) return [];
  const local = await agentsDeviceSnapshot().catch(() => null);
  if (!local?.device || local.device.status === "revoked") return [];
  const device = await ensureAgentDevice(local.device).catch(() => null);
  if (!device) return [];
  return [
    {
      deviceId: device.id,
      kind: "workspace",
      opaqueRef: workspaceGrantRef(device.id),
      displayName: "Misty browser",
      capabilities: workspaceCapabilities(),
      metadata: { source: "desktop" },
    },
  ];
}
