import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  ListRow,
  PaneLoading,
  TerminalProjectActions,
  TerminalWorkspaceBar,
  Text,
  notify,
} from "@misty/ui";
import { FolderOpen, Laptop, LogOut, PanelsTopLeft, SquareTerminal, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { computerDevicesOf, useRemoteDevicesStore } from "@/features/account";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { claimShortcuts } from "@/features/shortcuts";
import { confirmAction } from "@/shared/lib/confirm_action";
import { errorText } from "@/shared/lib/format";
import { folderName } from "@/features/agents/engines/engines_api";
import { useHerdrLaunchStage } from "./HerdrLaunchFrame";
import { initialHerdrGrid } from "./herdr_launch_grid";
import { TerminalView } from "./TerminalView";
import {
  closePairedShell,
  connectPairedShell,
  isPairedHerdr,
  openPairedShell,
  pairedInventory,
  type Machine,
  type PairedShell,
} from "./paired_terminal";

type Props = {
  shell?: PairedShell;
  scope: string;
  picking: boolean;
  onPick: (open: boolean) => void;
  onSelect: (shell?: PairedShell) => void;
};

function ComputerPicker({
  scope,
  onPick,
  onSelect,
  initialMachine,
}: Pick<Props, "scope" | "onPick" | "onSelect"> & { initialMachine?: Machine }) {
  const [machine, setMachine] = useState(initialMachine);
  const [thisId, setThisId] = useState<string>();
  const [inventory, setInventory] = useState<Awaited<ReturnType<typeof pairedInventory>>>();
  const [error, setError] = useState<string | null>(null);
  const [retry, setRetry] = useState(0);
  const [opening, setOpening] = useState(false);
  const mounted = useRef(false);
  const stage = useHerdrLaunchStage();
  const authorized = useRef(inventory);
  const devices = useRemoteDevicesStore((state) => state.devices);
  const computers = computerDevicesOf(devices).filter(
    (device) => device.id.toLowerCase() !== thisId,
  );
  const selected = computers.find((device) => device.id === machine?.id);
  const lostAccess = Boolean(machine && thisId && (!selected?.online || !selected.remote_control));
  const unavailable = "Check that this computer is online and remote control is enabled.";

  // A live offline/revoked event must also invalidate the folder list. Returning
  // online alone cannot bring back a stale project or reconnect control.
  useLayoutEffect(() => {
    authorized.current = lostAccess ? undefined : inventory;
    if (!lostAccess) return;
    setInventory(undefined);
    setError(unavailable);
  }, [lostAccess, inventory]);

  useEffect(() => {
    let active = true;
    mounted.current = true;
    const load = async () => {
      setError(null);
      const [id] = await Promise.all([
        thisComputerDeviceId(),
        useRemoteDevicesStore.getState().load(),
      ]);
      if (!active) return;
      if (!id || useRemoteDevicesStore.getState().error)
        throw new Error("Could not load this account’s computers.");
      setThisId(id.toLowerCase());
      if (!machine) return;
      if (id.toLowerCase() === machine.id.toLowerCase()) throw new Error(unavailable);
      const list = await pairedInventory(scope, machine);
      if (active) setInventory(list);
    };
    void load().catch((reason: unknown) => {
      if (active) setError(errorText(reason));
    });
    return () => {
      active = false;
      mounted.current = false;
    };
  }, [scope, machine, retry]);

  function refresh(next = machine) {
    setMachine(next);
    setThisId(undefined);
    setInventory(undefined);
    setError(null);
    setRetry((n) => n + 1);
  }
  const pick = (shell: PairedShell) => {
    onSelect(shell);
    onPick(false);
  };
  const start = async (folder: string, herdr = false) => {
    if (opening || lostAccess || !machine || !inventory?.folders.includes(folder)) return;
    if (herdr && !inventory.herdr) return;
    setOpening(true);
    try {
      const grid = herdr ? await initialHerdrGrid(stage.current) : undefined;
      if (!mounted.current || authorized.current !== inventory) return;
      const shell = await openPairedShell(scope, machine, folder, herdr, grid);
      if (mounted.current && authorized.current === inventory) pick(shell);
    } catch (reason) {
      if (mounted.current) notify({ tone: "error", message: errorText(reason) });
    } finally {
      if (mounted.current) setOpening(false);
    }
  };
  const loading = machine ? !inventory : !thisId;
  return (
    <Dialog open onOpenChange={(open) => !opening && onPick(open)}>
      <DialogContent tone="page" hideClose={opening}>
        <DialogHeader>
          <DialogTitle>{machine?.name ?? "Choose computer"}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {loading || error || lostAccess ? (
            <PaneLoading
              label={machine ? "Loading projects and sessions" : "Loading computers"}
              what={machine ? "projects and sessions" : "paired computers"}
              error={lostAccess ? unavailable : error}
              onRetry={() => refresh()}
            />
          ) : machine && inventory ? (
            <div className="flex min-w-0 flex-col gap-2">
              <Text size="meta" tone="muted">
                Commands run on {machine.name}. Misty relays input and output between your devices.
              </Text>
              {!inventory.herdr && inventory.folders.length > 0 && (
                <Text size="meta" tone="muted">
                  Shells are available. Update Misty on {machine.name} to start Herdr.
                </Text>
              )}
              {inventory.shells.map((shell) => (
                <ListRow
                  key={shell.id}
                  asChild
                  leading={isPairedHerdr(shell.id) ? PanelsTopLeft : SquareTerminal}
                  label={
                    (isPairedHerdr(shell.id) ? "Herdr" : "Shell") +
                    " in " +
                    folderName(shell.folder)
                  }
                  description={shell.folder}
                  trailing={
                    <Button disabled={opening} onClick={() => pick(shell)}>
                      Reconnect
                    </Button>
                  }
                >
                  <span className="cursor-default" />
                </ListRow>
              ))}
              {inventory.folders.map((folder) => (
                <ListRow
                  key={folder}
                  asChild
                  leading={FolderOpen}
                  label={folderName(folder)}
                  description={folder}
                  trailing={
                    <TerminalProjectActions
                      project={folder}
                      busy={opening}
                      onShell={() => void start(folder)}
                      onHerdr={
                        inventory.herdr &&
                        !inventory.shells.some(
                          (shell) => shell.folder === folder && isPairedHerdr(shell.id),
                        )
                          ? () => void start(folder, true)
                          : undefined
                      }
                    />
                  }
                >
                  <span className="cursor-default" />
                </ListRow>
              ))}
              {!inventory.folders.length && (
                <EmptyState
                  title="No active personal projects"
                  line="Start a personal agent in a linked project on that computer first."
                />
              )}
            </div>
          ) : (
            <div className="flex min-w-0 flex-col gap-2">
              <ListRow
                leading={Laptop}
                label="This computer"
                onOpen={() => {
                  onSelect(undefined);
                  onPick(false);
                }}
              />
              {computers.map((device) => {
                const available = device.online && device.remote_control;
                return (
                  <ListRow
                    key={device.id}
                    disabled={!available}
                    leading={Laptop}
                    label={device.name}
                    description={
                      !device.online
                        ? "Offline"
                        : !device.remote_control
                          ? "Remote control is off"
                          : "Online"
                    }
                    onOpen={
                      available ? () => refresh({ id: device.id, name: device.name }) : undefined
                    }
                  />
                );
              })}
              <Text size="meta" tone="muted">
                To connect, enable two-factor authentication and turn on remote control in Settings
                on your other computer.
              </Text>
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          {!loading && !error && !lostAccess && (
            <Button variant="quiet" disabled={opening} onClick={() => refresh()}>
              {machine ? "Refresh projects and sessions" : "Refresh computers"}
            </Button>
          )}
          {machine && (
            <Button
              disabled={opening}
              onClick={() => {
                setMachine(undefined);
                setThisId(undefined);
                setInventory(undefined);
                setError(null);
              }}
            >
              Back
            </Button>
          )}
          <Button disabled={opening} onClick={() => onPick(false)}>
            Cancel
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function ConnectedShell({
  shell,
  onSelect,
  onPick,
  onSwitch,
}: Required<Pick<Props, "shell" | "onSelect" | "onPick">> & { onSwitch(): void }) {
  const herdr = isPairedHerdr(shell.id);
  const stage = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => claimShortcuts(stage.current!, (event) => !event.metaKey), []);
  const connect = useCallback(
    (write: (bytes: Uint8Array, reset: boolean) => void, interrupt: (error: unknown) => void) =>
      connectPairedShell(shell, write, interrupt),
    [shell],
  );
  const close = async () => {
    if (
      !(await confirmAction(
        herdr
          ? "Disconnect this client on " + shell.machine.name + ". Herdr manages its running panes."
          : "This ends the shell and its running processes on " + shell.machine.name + ".",
        herdr ? "Close paired Herdr client?" : "Close paired shell?",
      ))
    )
      return;
    try {
      await closePairedShell(shell);
      onSelect(undefined);
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    }
  };
  return (
    <div data-misty-herdr={herdr || undefined} className="terminal-panel h-full min-w-0">
      <TerminalWorkspaceBar
        value={herdr ? "herdr" : "shells"}
        onChange={onSwitch}
        onChooseComputer={() => onPick(true)}
        session={{
          label: folderName(shell.folder) + " on " + shell.machine.name,
          full: shell.folder + " on " + shell.machine.name,
        }}
      >
        <IconButton label="Detach and return to this computer" onClick={() => onSelect(undefined)}>
          <LogOut />
        </IconButton>
        <IconButton
          label={herdr ? "Close paired Herdr client" : "Close paired shell"}
          onClick={() => void close()}
        >
          <X />
        </IconButton>
      </TerminalWorkspaceBar>
      <div className="flex min-h-0 flex-1 flex-col" ref={stage}>
        <TerminalView
          id={shell.id}
          cwd={shell.folder}
          connectPeer={connect}
          pairedHerdr={herdr}
          focused
          attachOnly
          onCloseTab={() => void close()}
        />
      </div>
    </div>
  );
}

export default function PairedTerminal(props: Props) {
  const [initialMachine, setInitialMachine] = useState<Machine>();
  const pick = (open: boolean, machine?: Machine) => {
    setInitialMachine(open ? machine : undefined);
    props.onPick(open);
  };
  return (
    <>
      {props.shell?.scope === props.scope && (
        <ConnectedShell
          key={JSON.stringify([props.scope, props.shell.machine.id, props.shell.id])}
          shell={props.shell}
          onSelect={props.onSelect}
          onPick={pick}
          onSwitch={() => pick(true, props.shell?.machine)}
        />
      )}
      {props.picking && (
        <ComputerPicker
          key={props.scope}
          scope={props.scope}
          initialMachine={initialMachine}
          onPick={pick}
          onSelect={props.onSelect}
        />
      )}
    </>
  );
}
