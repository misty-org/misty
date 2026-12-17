// T3 useHostConnectionChecks and ConnectionDiagnosisDetails (3230a8a3,
// MIT © 2026 T3 Tools Inc.). Use only the signed Personal inventory already
// required by the paired terminal. Report capabilities, never paths or titles.
import { useLayoutEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  PaneLoading,
  PropertyList,
  Text,
} from "@misty/ui";
import { useRemoteDevicesStore } from "@/features/account";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { pairedInventory, requireMachine, type Machine } from "./paired_terminal";

type Report = { herdr: boolean; projects: number; sessions: number };
type Props = { scope: string; machine: Machine; openTerminal?: () => void };

export function TerminalConnectionCheck({ scope, machine, openTerminal }: Props) {
  const [report, setReport] = useState<Report | null | "checking">();
  const request = useRef<symbol | null>(null);
  const eligible = useRemoteDevicesStore(
    (state) =>
      !state.error &&
      state.devices.some(
        (device) => device.id === machine.id && device.online && device.remote_control,
      ),
  );
  useLayoutEffect(() => {
    setReport(undefined);
    return () => {
      request.current = null;
    };
  }, [scope, machine.id, eligible]);

  function cancel() {
    request.current = null;
    setReport(undefined);
  }

  async function check() {
    if (!eligible || request.current) return;
    const attempt = Symbol();
    request.current = attempt;
    setReport("checking");
    try {
      requireMachine(scope, machine);
      const [device] = await Promise.all([
        thisComputerDeviceId(),
        useRemoteDevicesStore.getState().load(),
      ]);
      if (request.current !== attempt) return;
      if (
        !device ||
        device.toLowerCase() === machine.id.toLowerCase() ||
        useRemoteDevicesStore.getState().error
      )
        throw Error();
      const { herdr, folders, shells } = await pairedInventory(scope, machine);
      if (request.current === attempt)
        setReport({ herdr, projects: folders.length, sessions: shells.length });
    } catch {
      if (request.current === attempt) setReport(null);
    } finally {
      if (request.current === attempt) request.current = null;
    }
  }

  if (!eligible) return null;
  return (
    <>
      <Button
        variant="secondary"
        aria-label={"Check terminal on " + machine.name}
        onClick={() => void check()}
      >
        Check terminal
      </Button>
      <Dialog
        open={report !== undefined}
        onOpenChange={(open) => {
          if (!open) cancel();
        }}
      >
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Terminal on {machine.name}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid min-w-0 gap-3">
            {report && report !== "checking" ? (
              <>
                <PropertyList
                  layout="grouped"
                  items={[
                    { label: "Authenticated connection", value: "Connected" },
                    { label: "Herdr support", value: report.herdr ? "Available" : "Update needed" },
                    { label: "Approved projects", value: String(report.projects) },
                    { label: "Available sessions", value: String(report.sessions) },
                  ]}
                />
                <Text size="meta" tone="muted" wrap>
                  {report.projects
                    ? "Choose this computer in Personal Terminal to attach to a session or start one."
                    : "Open an approved Personal project on that computer before starting a shell."}
                </Text>
              </>
            ) : (
              <PaneLoading
                label="Checking this computer"
                what="the paired terminal"
                error={
                  report === null
                    ? "Check that Misty on the other computer is online and up to date, with remote control enabled."
                    : null
                }
                onRetry={() => void check()}
              />
            )}
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" onClick={cancel}>
              {report === "checking" ? "Cancel" : "Done"}
            </Button>
            {report && report !== "checking" && openTerminal && (
              <Button
                variant="primary"
                onClick={() => {
                  cancel();
                  openTerminal();
                }}
              >
                Open Terminal
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
