import { useLayoutEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { terminalTheme } from "../../src/shared/lib/terminal/appearance";
import { activateTerminalUnicodeProvider } from "../../src/shared/lib/terminal/terminal_unicode";
import {
  fitTerminalGrid,
  herdrGridOptions,
  terminalTypography,
} from "../../src/features/agents/context-panel/terminal/terminal_rendering";
import "@xterm/xterm/css/xterm.css";
import "../../src/features/agents/context-panel/terminal/terminal.css";

const pane = { id: "tui-fef09c57-afdc-4dd1-b7eb-f24901d85902", folder: "", running: true };
export const terminalAPI = { modeTabs: async () => [] };
export const startPrivateHerdr = async (_scope: string, grid: { cols: number; rows: number }) => {
  document.body.dataset.launches = String(Number(document.body.dataset.launches || 0) + 1);
  document.body.dataset.launchGrid = JSON.stringify(grid);
  return pane;
};
export const claimShortcuts = () => () => {};
export const onTerminalClosed = () => () => {};
export const modeTerminalKey = () => "test";
export const recoverModeTabs = () => {};
export const terminalSessionName = () => "Test session";
export const folderName = () => "";
export const scratchTerminalLabel = "Private";
export const TERMINAL_GONE = "No longer running";
export const errorText = String;
export function confirmAction() {
  throw Error("No writes in a geometry fixture");
}
export const chooseTerminalFolder = confirmAction;
export const openLinkedTerminal = confirmAction;
export const clearTerminalSessionState = confirmAction;

// Same view and host elements as TerminalView, without its native bindings.
// The in-memory xterm uses the real Herdr grid options, theme and FitAddon.
export function TerminalView() {
  const host = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const node = host.current!;
    const term = new Terminal({
      ...terminalTypography(true),
      ...herdrGridOptions(),
      theme: terminalTheme("herdr"),
      allowProposedApi: true,
      disableStdin: true,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(node);
    term.loadAddon(new Unicode11Addon());
    activateTerminalUnicodeProvider(term);
    const measure = () => {
      if (!fitTerminalGrid(node, fit, true)) return;
      node.dataset.cols = String(term.cols);
      node.dataset.rows = String(term.rows);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    measure();
    const fixture = {
      writeHerdrSample: (bytes: number[]) =>
        new Promise<void>((done) => term.write(Uint8Array.from(bytes), done)),
      readHerdrRows: () =>
        Array.from({ length: term.rows }, (_, i) =>
          term.buffer.active.getLine(i)?.translateToString(true),
        ),
    };
    Object.assign(window, fixture);
    return () => {
      for (const key of Object.keys(fixture)) Reflect.deleteProperty(window, key);
      observer.disconnect();
      term.dispose();
    };
  }, []);
  return (
    <div className="terminal-view" data-terminal-renderer="herdr">
      <div ref={host} className="terminal-host" data-testid="terminal-host" />
    </div>
  );
}
