import {
  closeShell,
  connectShell,
  disconnected,
  openShell,
  shellInventory,
} from "@misty/work/terminal/device_shell";
import { useRemoteDevicesStore } from "@/features/account";
import { spaceWindow, useProfileWindowStore } from "@/features/app-windows";
import { agentAccountId, isSignedIn } from "@/features/agents/personal/agent_account";

export type Machine = { id: string; name: string };
export type PairedShell = { machine: Machine; scope: string; id: string; folder: string };

export function requireMachine(scope: string, machine: Machine) {
  const { profile, windowId } = useProfileWindowStore.getState();
  const account = agentAccountId();
  const spaceId = spaceWindow().spaceId;
  const personalScope = JSON.stringify([account, profile.id, windowId, null]);
  const globalScope = JSON.stringify([account, profile.id, windowId, "global"]);
  const allowed =
    isSignedIn() && (scope === globalScope || (scope === personalScope && spaceId === null));
  if (!allowed) throw new Error("Return to the original Personal workspace to use this computer.");
  const host = useRemoteDevicesStore.getState().devices.find((row) => row.id === machine.id);
  if (!host?.online || !host.remote_control) throw new Error(disconnected);
}

const shellOf = ({ machine, id, folder }: PairedShell) => ({ computerId: machine.id, id, folder });

export async function pairedInventory(scope: string, machine: Machine) {
  const { folders, shells } = await shellInventory(machine.id, () =>
    requireMachine(scope, machine),
  );
  return {
    folders,
    shells: shells.map(({ id, folder }): PairedShell => ({ machine, scope, id, folder })),
  };
}

export async function openPairedShell(
  scope: string,
  machine: Machine,
  folder: string,
): Promise<PairedShell> {
  const { id } = await openShell(machine.id, folder, () => requireMachine(scope, machine));
  return { scope, machine, folder, id };
}

export const closePairedShell = (shell: PairedShell) =>
  closeShell(shellOf(shell), () => requireMachine(shell.scope, shell.machine));

export const connectPairedShell = (
  shell: PairedShell,
  write: (bytes: Uint8Array, reset: boolean) => void,
  interrupt: (error: unknown) => void,
) =>
  connectShell(
    shellOf(shell),
    () => requireMachine(shell.scope, shell.machine),
    write,
    interrupt,
  );
