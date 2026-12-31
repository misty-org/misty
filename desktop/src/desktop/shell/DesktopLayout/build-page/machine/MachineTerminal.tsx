import { useCallback, useEffect, useRef } from "react";
import { Plus, X } from "lucide-react";
import { ChoiceGroup, EmptyState, FramedBar, IconButton, Text } from "@misty-ui/desktop";
import { TerminalView } from "@/features/agents/workScreens";
import {
  connectMachineTerminal,
  dropMachineTerminal,
  endMachineTerminal,
  newMachineTerminal,
  showMachineTerminal,
  useMachineTerminals,
} from "./machineTerminalHelpers";
import { useMachineAction, type MachineChat } from "./useMachine";

/** A shell inside a chat's computer. */
export function MachineTerminal({ chat, on }: { chat: MachineChat; on: boolean }) {
  const { conversation, host } = chat;
  const open = useMachineTerminals((state) => state.byChat[conversation]);
  const { busy, run } = useMachineAction();
  const active = open?.active ?? "";
  const start = useCallback(
    () => run(() => newMachineTerminal({ conversation, host })),
    [conversation, host, run],
  );

  // Opening the tool opens the first shell. One the person closed stays closed.
  const asked = useRef(false);
  useEffect(() => {
    if (!on || open || asked.current) return;
    asked.current = true;
    void start();
  }, [on, open, start]);

  const connectPeer = useCallback(
    (write: (bytes: Uint8Array, reset: boolean) => void, interrupt: (error: unknown) => void) =>
      connectMachineTerminal({ conversation, host }, active, write, interrupt),
    [active, conversation, host],
  );

  if (!on && !active)
    return <EmptyState title="Its computer isn’t on" line="Start it to open a terminal." explain />;
  const close = () => void run(() => endMachineTerminal({ conversation, host }, active));
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        aria-label="Terminals"
        start={
          open && open.ids.length > 1 ? (
            <ChoiceGroup
              label="Terminal"
              size="sm"
              value={active}
              options={open.ids.map((id, index) => ({ value: id, label: `Terminal ${index + 1}` }))}
              onChange={(id) => showMachineTerminal(conversation, id)}
            />
          ) : (
            <Text size="meta" tone="muted">
              A shell inside its computer
            </Text>
          )
        }
      >
        <IconButton label="New terminal" disabled={busy || !on} onClick={() => void start()}>
          <Plus />
        </IconButton>
        {active ? (
          <IconButton label="Close terminal" disabled={busy} onClick={close}>
            <X />
          </IconButton>
        ) : null}
      </FramedBar>
      <div className="min-h-0 flex-1">
        {active ? (
          <TerminalView
            key={active}
            id={`machine-${active}`}
            cwd=""
            connectPeer={connectPeer}
            onCloseTab={close}
            onGone={() => dropMachineTerminal(conversation, active)}
          />
        ) : (
          <EmptyState
            title="No terminal is open"
            action={{
              label: "Open a terminal",
              variant: "secondary",
              disabled: busy || !on,
              onClick: () => void start(),
            }}
          />
        )}
      </div>
    </div>
  );
}
