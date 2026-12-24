export interface WhereToRunDevice {
  id: string;
  name?: string;
  online: boolean;
  remoteControl?: boolean;
}

export interface WhereToRunWorkspace {
  id: string;
  computerId: string;
}

export type WhereToRunResult =
  | { kind: "ready"; deviceId: string; workspaceId?: string }
  | { kind: "choose_device"; reason: string }
  | { kind: "unavailable"; reason: string };

/**
 * Resolves whether a Bot's work can run on an explicitly chosen device and workspace.
 * Never performs silent fallback to another computer or another workspace.
 */
export function whereToRun<Device extends WhereToRunDevice, Workspace extends WhereToRunWorkspace>(
  devices: readonly Device[],
  workspaces: readonly Workspace[],
  picked: { device?: string | null; workspace?: string | null },
): WhereToRunResult {
  if (devices.length === 0) {
    return { kind: "unavailable", reason: "No computers are connected to this account." };
  }

  const deviceId = picked.device?.trim();
  if (!deviceId) {
    const anyReachable = devices.some((item) => item.online && item.remoteControl !== false);
    if (!anyReachable) {
      return { kind: "unavailable", reason: "No reachable computers are online right now." };
    }
    return { kind: "choose_device", reason: "Choose which computer should run this work." };
  }

  const device = devices.find((item) => item.id === deviceId);
  if (!device) {
    return {
      kind: "unavailable",
      reason: "The chosen computer is no longer available on this account.",
    };
  }

  const deviceLabel = device.name?.trim() || device.id;
  if (!device.online || device.remoteControl === false) {
    return { kind: "unavailable", reason: deviceAsleep(deviceLabel) };
  }

  const workspaceId = picked.workspace?.trim();
  if (workspaceId) {
    const onDevice = workspaces.find(
      (item) => item.id === workspaceId && item.computerId === device.id,
    );
    if (!onDevice) {
      return {
        kind: "unavailable",
        reason: `This workspace isn't on ${deviceLabel}.`,
      };
    }
    return { kind: "ready", deviceId: device.id, workspaceId: onDevice.id };
  }

  return { kind: "ready", deviceId: device.id };
}

export const deviceAsleep = (name: string) =>
  `${name} is asleep or offline. Pick another device or wake it.`;

export const noWorkspacesOn = (name: string) =>
  `${name} has no workspaces yet. Open a folder in Misty there first.`;
