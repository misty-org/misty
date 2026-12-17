// Adapted from Orca terminal-pane/input/keyboard/terminal-{shortcut-policy,
// keyboard-event-handlers,keyboard-action-dispatch}.ts (298e05870a).
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { notify } from "@misty/ui";
import type { Terminal } from "@xterm/xterm";
import { QuickCommandsContext } from "./quick_commands";
import { useContext, useLayoutEffect, useRef, type RefObject } from "react";
import { claimShortcuts, shortcutBindingMatches } from "@/features/shortcuts";
import { terminalCommands } from "@/shared/shortcuts/terminal_commands";
import { canFocusPane, hiddenPanel } from "./terminal_dom";
import { scrollTerminalKey, terminalCycleKey } from "./mode_keys";
import type { TerminalPaneActions } from "./TerminalContextMenu";

interface Controls {
  projected: boolean;
  quick?: () => void;
  paneActions?: TerminalPaneActions;
  close(): void;
  find?: () => void;
}

function actionFor(e: KeyboardEvent, { projected, paneActions, quick }: Controls) {
  if (e.defaultPrevented || e.isComposing || e.keyCode === 229 || e.getModifierState("AltGraph"))
    return;
  if (!e.metaKey && !e.ctrlKey && !e.altKey && e.key !== "Insert" && !/^F\d+$/.test(e.key)) return;
  for (const { id } of terminalCommands) {
    if (projected && id !== "terminal.toggleNativeChat" && id !== "terminal.copySessionId")
      continue;
    // Leave Misty's global Open Chat available without a matching saved session.
    if (id === "terminal.toggleNativeChat" && !paneActions?.toggleNativeChat) continue;
    if (id === "tab.openQuickCommandsMenu" && !quick) continue;
    if (shortcutBindingMatches(id, e)) return id;
  }
}

function dispatch(
  action: string,
  term: Terminal,
  { close, find, quick, paneActions: pane }: Controls,
  current: () => boolean,
) {
  switch (action) {
    case "tab.openQuickCommandsMenu":
      if (current()) quick?.();
      break;
    case "terminal.copySelection":
      if (!navigator.clipboard?.writeText) {
        notify({ tone: "error", message: "Clipboard access is unavailable." });
        break;
      }
      void navigator.clipboard
        .writeText(term.getSelection())
        .catch(() => notify({ tone: "error", message: "Couldn't copy the selection." }));
      break;
    case "terminal.selectAll":
      term.selectAll();
      break;
    case "terminal.paste":
      if (!navigator.clipboard?.readText) {
        notify({ tone: "error", message: "Clipboard access is unavailable." });
        break;
      }
      void navigator.clipboard
        .readText()
        .then((text) => {
          if (text && current()) term.paste(text);
        })
        .catch(() => notify({ tone: "error", message: "Couldn't paste into this terminal." }));
      break;
    case "terminal.search":
      find?.();
      break;
    case "terminal.clear":
      term.clear();
      break;
    case "terminal.focusNextPane":
      pane?.cycle?.(false);
      break;
    case "terminal.focusPreviousPane":
      pane?.cycle?.(true);
      break;
    case "terminal.equalizePaneSizes":
      pane?.equalize?.();
      break;
    case "terminal.expandPane":
      pane?.zoom?.();
      break;
    case "terminal.setTitle":
      pane?.rename?.();
      break;
    case "terminal.toggleNativeChat":
      pane?.toggleNativeChat?.();
      break;
    case "terminal.clearPaneTitle":
      pane?.clearTitle?.();
      break;
    case "terminal.copySessionId":
      if (pane?.copySessionId) pane.copySessionId();
      else notify({ tone: "error", message: "No verified agent session to copy." });
      break;
    case "terminal.closePane":
      close();
      break;
    case "terminal.splitRight":
      if (!pane?.busy) pane?.split("horizontal");
      break;
    case "terminal.splitDown":
      if (!pane?.busy) pane?.split("vertical");
      break;
  }
}

export function useShellShortcuts(
  hostRef: RefObject<HTMLElement | null>,
  terminal: RefObject<Terminal | null>,
  enabled: boolean,
  controls: Controls,
) {
  const quick = useContext(QuickCommandsContext)?.open;
  const latest = useRef(controls);
  useLayoutEffect(() => {
    latest.current = { ...controls, quick };
  });
  const { projected } = controls;
  useLayoutEffect(() => {
    const host = hostRef.current;
    const surface = projected
      ? host?.parentElement?.querySelector<HTMLElement>('[data-slot="terminal-chat"]')
      : host;
    if (!enabled || !surface || !host) return;
    const owner = () =>
      surface.isConnected && !surface.closest(hiddenPanel) && !surface.closest("[data-tab-kept]");
    const claim = claimShortcuts(surface, (event) => {
      if (!owner()) return false;
      if (
        !projected &&
        (scrollTerminalKey(event) ||
          terminalCycleKey(event) ||
          (event.ctrlKey &&
            !event.altKey &&
            !event.metaKey &&
            !event.shiftKey &&
            /^[a-z]$/i.test(event.key)))
      )
        return true;
      return !!actionFor(event, latest.current);
    });
    // The native input-source action only suppresses xterm's key lifecycle.
    // Do not cancel the OS default, emulate input or change system preferences.
    const consumed = new Set<string>();
    const key = (event: KeyboardEvent) => event.code || event.key;
    const release = (event: KeyboardEvent) => {
      if (!consumed.has(key(event))) return;
      event.stopImmediatePropagation();
      if (event.type === "keyup") consumed.delete(key(event));
    };
    const reset = () => consumed.clear();
    const down = (event: KeyboardEvent) => {
      if (!owner() || document.documentElement.dataset.shortcutCapture === "true") return;
      const term = terminal.current;
      if (!term) return;
      const action = actionFor(event, latest.current);
      if (!action || (action === "terminal.copySelection" && !term.getSelection())) return;
      consumed.add(key(event));
      event.stopImmediatePropagation();
      if (action === "terminal.switchInputSource") return;
      // Let WebKit deliver a trusted paste event to xterm's textarea. In
      // particular, Cmd+V must not trigger a second clipboard permission prompt.
      if (
        action === "terminal.paste" &&
        event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        (event.code === "KeyV" || event.key.toLowerCase() === "v")
      )
        return;
      event.preventDefault();
      if (event.repeat) return;
      dispatch(
        action,
        term,
        latest.current,
        () =>
          terminal.current === term &&
          !latest.current.projected &&
          owner() &&
          host.contains(document.activeElement),
      );
    };
    surface.addEventListener("keydown", down, true);
    surface.addEventListener("keypress", release, true);
    surface.addEventListener("keyup", release, true);
    surface.addEventListener("focusout", reset, true);
    if (projected && canFocusPane(surface))
      surface.querySelector("button")?.focus({ preventScroll: true });
    return () => {
      claim();
      surface.removeEventListener("keydown", down, true);
      surface.removeEventListener("keypress", release, true);
      surface.removeEventListener("keyup", release, true);
      surface.removeEventListener("focusout", reset, true);
    };
  }, [hostRef, terminal, enabled, projected]);
}
