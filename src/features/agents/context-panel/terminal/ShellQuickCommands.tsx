// Orca TabBarQuickCommandsMenu.tsx and use-terminal-quick-command-hosts.ts,
// 298e0587 (MIT © 2026 Lovecast Inc.). The sole destination is a new local tab.
import { useContext, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Zap } from "lucide-react";
import { IconButton, TerminalQuickCommands, notify, type TerminalQuickCommand } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import { useShortcutLabel } from "@/features/shortcuts";
import {
  commandOwner,
  isSource,
  readCommands,
  stageCommand,
  stagedHere,
  updateCommands,
  QuickCommandsContext,
  type StagedCommand,
  type CommandOwner,
} from "./quick_commands";
import { useTerminalStore } from "./terminal_store";

export function QuickCommandsButton() {
  const opener = useContext(QuickCommandsContext)?.open;
  const shortcut = useShortcutLabel("tab.openQuickCommandsMenu");
  return (
    <IconButton
      label="Quick Commands"
      shortcut={shortcut || undefined}
      disabled={!opener}
      onClick={opener}
    >
      <Zap />
    </IconButton>
  );
}
export function ShellQuickCommands({
  scope,
  blocked,
  children,
}: {
  scope: string;
  blocked: boolean;
  children: ReactNode;
}) {
  const [owner, setOwner] = useState<CommandOwner>();
  const [stage, setStage] = useState<StagedCommand>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const ticket = useRef<symbol | undefined>(undefined);
  const opening = useRef(false);
  const [, refresh] = useState(0);
  const dismiss = () => {
    ticket.current = undefined;
    opening.current = false;
    setOwner(undefined);
    setStage(undefined);
    setError("");
    setBusy(false);
  };
  const open = () => {
    if (blocked || opening.current || stage || owner) return;
    const next = commandOwner(scope);
    if (!next) {
      notify({ tone: "error", message: "Return to the original signed-in window and Space." });
      return;
    }
    ticket.current = Symbol();
    setOwner(next);
  };
  useLayoutEffect(() => {
    if (!owner && !stage) return;
    if (blocked) {
      dismiss();
      return;
    }
    const recheck = () => {
      if ((owner && !opening.current && !isSource(owner)) || (stage && !stagedHere(stage)))
        dismiss();
    };
    recheck();
    const unlisten = useTerminalStore.subscribe(recheck);
    const profile = useProfileWindowStore.subscribe((next, prev) => {
      if (next.windowId !== prev.windowId || next.profile.id !== prev.profile.id) dismiss();
    });
    const leave = onSpaceWindowSwitch(dismiss);
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    return () => {
      unlisten();
      profile();
      leave();
      window.removeEventListener(apiSessionInvalidEvent, dismiss);
    };
  }, [owner, stage, blocked]);
  useLayoutEffect(
    () => () => {
      ticket.current = undefined;
    },
    [scope],
  );
  const list = owner ? readCommands(owner) : undefined;
  function update(entry: TerminalQuickCommand, remove = false) {
    if (!owner || !list || busy || !updateCommands(owner, list, entry, remove)) {
      dismiss();
      return false;
    }
    setError("");
    refresh((v) => v + 1);
    return true;
  }
  async function launch(entry: TerminalQuickCommand) {
    if (!owner || !ticket.current || opening.current) return;
    const current = ticket.current;
    opening.current = true;
    setBusy(true);
    setError("");
    try {
      const next = await stageCommand(owner, entry, () => current === ticket.current);
      if (current !== ticket.current) return;
      if (!next) {
        dismiss();
        return;
      }
      setOwner(undefined);
      setStage(next);
    } catch {
      if (current === ticket.current)
        setError(
          "Couldn’t open a private terminal. Check the active workspace or copy the command.",
        );
    } finally {
      if (current === ticket.current) {
        opening.current = false;
        setBusy(false);
      }
    }
  }
  async function copy(entry: TerminalQuickCommand) {
    if (
      !owner ||
      !ticket.current ||
      !isSource(owner) ||
      !readCommands(owner).commands.includes(entry)
    )
      return;
    const key = ticket.current;
    try {
      await navigator.clipboard.writeText(entry.command);
      if (key === ticket.current) notify({ message: "Command copied." });
    } catch {
      if (key === ticket.current) setError("Couldn’t copy this command.");
    }
  }
  return (
    <QuickCommandsContext.Provider
      value={{ open: blocked || stage || owner ? undefined : open, stage, dismiss }}
    >
      <div className="terminal-panel h-full min-w-0">{children}</div>
      {owner && list && (
        <TerminalQuickCommands
          commands={list.commands}
          mostRecent={list.recent}
          context={owner.folder || "this workspace’s private folder"}
          error={error}
          busy={busy}
          onOpen={(row) => void launch(row)}
          onCopy={(row) => void copy(row)}
          onClose={dismiss}
          onSave={(row) => update(row)}
          onDelete={(row) => update(row, true)}
        />
      )}
    </QuickCommandsContext.Provider>
  );
}
