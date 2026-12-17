// Orca's Insert action, guarded for one newly created private shell.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE. Revision 298e0587.
import { useContext, useLayoutEffect, useRef, useState, type RefObject } from "react";
import type { Terminal } from "@xterm/xterm";
import { TerminalQuickPrompt, notify } from "@misty/ui";
import {
  QuickCommandsContext,
  checkFreshTab,
  stagedHere,
  type StagedCommand,
} from "./quick_commands";
import { hiddenPanel } from "./terminal_dom";
import { useTerminalLive } from "./terminal_live";

type Host = RefObject<HTMLElement | null>;
type Shell = RefObject<Terminal | null>;
export function useQuickPrompt(id: string, host: Host, shell: Shell, visible: boolean) {
  const target = useContext(QuickCommandsContext);
  return target?.stage?.id === id && visible ? (
    <QuickPrompt stage={target.stage} dismiss={target.dismiss} host={host} shell={shell} />
  ) : null;
}

function prompt(term: Terminal) {
  const buffer = term.buffer?.active;
  if (
    !term.modes?.bracketedPasteMode ||
    buffer?.type !== "normal" ||
    !buffer.cursorX ||
    term.hasSelection()
  )
    return;
  const line = buffer.getLine(buffer.baseY + buffer.cursorY);
  if (!line || line.translateToString(true, buffer.cursorX)) return;
  const prefix = line.translateToString(false, 0, buffer.cursorX);
  if (prefix.trim()) return JSON.stringify([prefix, buffer.baseY, buffer.cursorX, buffer.cursorY]);
}
function QuickPrompt({
  stage,
  dismiss,
  host,
  shell,
}: {
  stage: StagedCommand;
  dismiss(): void;
  host: Host;
  shell: Shell;
}) {
  const [stamp, setStamp] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const issued = useRef(false);
  const live = useRef<symbol | undefined>(undefined);
  const close = useRef(dismiss);
  close.current = dismiss;
  useLayoutEffect(() => {
    const term = shell.current;
    const node = host.current;
    if (!term || !node || !stagedHere(stage)) {
      close.current();
      return;
    }
    const stampId = Symbol();
    live.current = stampId;
    const discard = () => {
      if (live.current !== stampId) return;
      live.current = undefined;
      close.current();
    };
    let observed = "";
    const observe = () => {
      if (live.current !== stampId) return;
      const value = prompt(term) ?? "";
      if (observed && value !== observed) {
        discard();
        return;
      }
      observed = value;
      setStamp(value);
    };
    const parsed = term.onWriteParsed(observe);
    const input = term.onData(discard);
    const cwd = term.parser.registerOscHandler(7, () => {
      discard();
      return false;
    });
    const changed = useTerminalLive.subscribe(() => {
      if (!stagedHere(stage)) discard();
    });
    const visibility = () => {
      if (document.visibilityState === "hidden") discard();
    };
    document.addEventListener("visibilitychange", visibility);
    observe();
    return () => {
      live.current = undefined;
      parsed.dispose();
      input.dispose();
      cwd.dispose();
      changed();
      document.removeEventListener("visibilitychange", visibility);
      // A replacement viewer must never inherit a previous shell's review.
      queueMicrotask(() => {
        if (!live.current) close.current();
      });
    };
  }, [host, shell, stage]);
  const valid = () => {
    const node = host.current;
    return (
      !!live.current &&
      stagedHere(stage) &&
      document.visibilityState !== "hidden" &&
      !!node?.isConnected &&
      !node.closest(hiddenPanel + ",[data-tab-kept]") &&
      node.closest("[data-terminal-pane]")?.getAttribute("data-terminal-pane") === stage.id &&
      node.closest("[data-terminal-pane]")?.getAttribute("data-focused") === "true"
    );
  };
  const copy = async () => {
    if (!valid()) return;
    try {
      await navigator.clipboard.writeText(stage.row.command);
      if (valid()) notify({ message: "Command copied." });
    } catch {
      if (valid()) setError("Clipboard access is unavailable.");
    }
  };
  const insert = async () => {
    const token = live.current;
    const term = shell.current;
    if (!valid() || issued.current || !term || !stamp || prompt(term) !== stamp) return;
    issued.current = true;
    setPending(true);
    try {
      if (
        !(await checkFreshTab(stage)) ||
        token !== live.current ||
        !valid() ||
        term !== shell.current ||
        prompt(term) !== stamp
      )
        throw Error();
      // xterm supplies bracketed paste framing. Never send Enter or replay.
      live.current = undefined;
      term.paste(stage.row.command);
      term.focus();
      close.current();
    } catch {
      if (token === live.current) {
        setError("Couldn’t verify the same fresh shell. Copy the command instead.");
        setPending(false);
      } else if (!live.current) close.current();
    }
  };
  return (
    <TerminalQuickPrompt
      entry={stage.row}
      ready={!!stamp && !error}
      busy={pending}
      error={error}
      onDismiss={dismiss}
      onCopy={() => void copy()}
      onInsert={() => void insert()}
    />
  );
}
