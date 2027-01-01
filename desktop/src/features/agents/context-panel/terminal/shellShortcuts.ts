import { notify } from "@misty-ui/desktop";
import type { Terminal } from "@xterm/xterm";
import { QuickCommandsContext } from "./quickCommands";
import { useContext, useLayoutEffect, useRef, type RefObject } from "react";
import { claimShortcuts, shortcutBindingMatches } from "@features/settings/shortcuts";
import { terminalCommands } from "@shared/shortcuts/terminalCommands";
import { hiddenPanel } from "./terminalDom";
import { scrollTerminalKey, terminalCycleKey } from "./modeKeys";
import type { TerminalPaneActions } from "./TerminalContextMenu";

interface Controls {
  quick?: () => void;
  paneActions?: TerminalPaneActions;
  close(): void;
  find?: () => void;
}

function actionFor(e: KeyboardEvent, { quick }: Controls) {
  if (e.defaultPrevented || e.isComposing || e.keyCode === 229 || e.getModifierState("AltGraph"))
    return;
  if (!e.metaKey && !e.ctrlKey && !e.altKey && e.key !== "Insert" && !/^F\d+$/.test(e.key)) return;
  for (const { id } of terminalCommands) {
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
    case "terminal.clearPaneTitle":
      pane?.clearTitle?.();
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
  useLayoutEffect(() => {
    const host = hostRef.current;
    if (!enabled || !host) return;
    const owner = () =>
      host.isConnected && !host.closest(hiddenPanel) && !host.closest("[data-tab-kept]");
    const claim = claimShortcuts(host, (event) => {
      if (!owner()) return false;
      if (
        scrollTerminalKey(event) ||
        terminalCycleKey(event) ||
        (event.ctrlKey &&
          !event.altKey &&
          !event.metaKey &&
          !event.shiftKey &&
          /^[a-z]$/i.test(event.key))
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
        () => terminal.current === term && owner() && host.contains(document.activeElement),
      );
    };
    host.addEventListener("keydown", down, true);
    host.addEventListener("keypress", release, true);
    host.addEventListener("keyup", release, true);
    host.addEventListener("focusout", reset, true);
    return () => {
      claim();
      host.removeEventListener("keydown", down, true);
      host.removeEventListener("keypress", release, true);
      host.removeEventListener("keyup", release, true);
      host.removeEventListener("focusout", reset, true);
    };
  }, [hostRef, terminal, enabled]);
}
