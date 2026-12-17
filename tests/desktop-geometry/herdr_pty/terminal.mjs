// Keep the real TerminalView, output subscriptions, input queue, xterm and
// viewer control. Only the native boundary and unrelated UI are fixtures.
import { createContext } from "react";
import { loadXterm as load } from "../../../src/shared/lib/terminal/xterm_loader";
export * from "../offline_herdr";

const session = "tui-fef09c57-afdc-4dd1-b7eb-f24901d85902";
const owner = '["test","test","window","space"]';
const otherOwner = '["test","test","window","other"]';
const otherSession = "tui-707cc2a4-5582-446c-b1e1-434f2ef0701a";
const clients = new Map([[otherOwner, otherSession]]);
const fixture = (globalThis.tty = {
  inputs: [],
  attached: 0,
  detached: 0,
  current: session,
  events: [],
});

export async function loadXterm() {
  const modules = await load();
  class ObservedTerminal extends modules.Terminal {
    loadAddon(addon) {
      super.loadAddon(addon);
      if (modules.ImageAddon && addon instanceof modules.ImageAddon) fixture.images = addon;
      if (modules.WebglAddon && addon instanceof modules.WebglAddon) fixture.webgl = addon;
    }
    open(host) {
      super.open(host);
      fixture.term = this;
    }
  }
  return { ...modules, Terminal: ObservedTerminal };
}

export const TERMINAL_OUTPUT_EVENT = "fixture-output";
export const TERMINAL_CLOSED_EVENT = "fixture-closed";
export const TERMINAL_STATE_EVENT = "fixture-state";
export function getCurrentWebview() {
  return {
    async listen(event, listener) {
      if (event === TERMINAL_OUTPUT_EVENT) {
        fixture.feed = (data, reset, id = fixture.current) =>
          listener({ payload: [{ id, data, reset }] });
      }
      return () => {};
    },
  };
}

export const terminalAPI = {
  async modeTabs(scope) {
    if (scope !== owner && scope !== otherOwner) throw Error("Unscoped inventory");
    const id = clients.get(scope);
    return id ? [{ id, folder: "", running: true, shown: true }] : [];
  },
  async open(id, folder, cols, rows, replay, attachOnly, scope) {
    if (
      id !== (scope === owner ? session : clients.get(scope)) ||
      folder !== "" ||
      !attachOnly ||
      !replay
    )
      throw Error("Unscoped attachment in the PTY fixture");
    clients.set(scope, id);
    fixture.current = id;
    fixture.events.push({ event: "open", id, scope });
    fixture.attachGrid = { cols, rows };
    await globalThis.connectFixture(true);
    fixture.attached++;
  },
  async write(id, bytes) {
    if (id !== fixture.current) throw Error("Unexpected input destination");
    fixture.events.push({ event: "input", id, bytes });
    fixture.inputs.push(bytes);
  },
  async resize(id, cols, rows, pixels) {
    if (id !== fixture.current) throw Error("Unexpected resize destination");
    fixture.events.push({ event: "resize", id, cols, rows });
    fixture.resizeGrid = { cols, rows, pixels };
  },
  async detach(scope, id) {
    if (id !== clients.get(scope)) throw Error("Unscoped detach");
    fixture.events.push({ event: "detach", id, scope });
    await globalThis.connectFixture(false);
    fixture.detached++;
  },
};

// Local Shells have their own command registry. It must never run in Herdr.
export const QuickCommandsContext = createContext(null);
export const useQuickPrompt = () => null;
export const shortcutBindingMatches = () => {
  throw new Error("A Shells shortcut claimed Herdr input.");
};
export const useTerminalFind = () => ({});
export const TerminalCopyMode = () => null;
export const TerminalContextMenu = () => null;
export const visibleScrollback = () => "";
export const isMacPlatform = () => true;
export const localTerminalLinks = () => [];
