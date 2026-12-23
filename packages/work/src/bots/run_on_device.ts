/**
 * Where a Bot's work would run: the device and workspace the owner picked, or the first that can do it. A device
 * that was picked stays picked when it sleeps.
 */
export function whereToRun<
  Device extends { id: string; online: boolean },
  Workspace extends { id: string; computerId: string },
>(
  devices: readonly Device[],
  workspaces: readonly Workspace[],
  picked: { device?: string; workspace?: string },
) {
  const has = (device: Device) => workspaces.some((item) => item.computerId === device.id);
  const awake = devices.filter((item) => item.online);
  const device =
    devices.find((item) => item.id === picked.device) ?? awake.find(has) ?? awake[0] ?? devices[0];
  const here = workspaces.filter((item) => item.computerId === device?.id);
  return {
    device,
    workspaces: here,
    workspace: here.find((item) => item.id === picked.workspace) ?? here[0],
  };
}

export const deviceAsleep = (name: string) =>
  `${name} is asleep or offline. Pick another device or wake it.`;

export const noWorkspacesOn = (name: string) =>
  `${name} has no workspaces yet. Open a folder in Misty there first.`;
