// Run only through misty-server/scripts/test-paired-herdr.sh --renderer.
// This fixture has no app profile. Its native signing bridge lives in a
// disposable Unix socket, while all PTY data uses the real relay WebSocket.
import { request } from "node:http";
import { resolve } from "node:path";
import { Worker } from "node:worker_threads";
import type { Terminal } from "@xterm/xterm";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import {
  dispatchRealtimeExtra,
  setRealtimeConnectionId,
  setRealtimeSender,
} from "@/api/realtime/realtime_extras";
import type { PairedShell } from "./paired_terminal";

interface Fixture {
  api: string;
  ticket: string;
  account: string;
  machine: string;
  viewer: string;
  folder: string;
}
const socketPath = process.env.MISTY_RENDERER_FIXTURE;
let fixture: Fixture;
const view: { current?: Terminal } = {};
const firstFrame = new WeakMap<Terminal, number[]>();
const keys = new WeakMap<Terminal, (event: KeyboardEvent) => boolean>();
let writes: number[] = [];
let space: string | null = null;

function native<T>(action: string, args: unknown = {}): Promise<T> {
  if (!socketPath?.match(/^\/(?:private\/)?tmp\/misty-viewer-\d+\/fixture\.sock$/))
    throw new Error("Missing isolated viewer socket");
  return new Promise((resolve, reject) => {
    const req = request({ socketPath, path: "/" + action, method: "POST" }, (res) => {
      let data = "";
      res.on("data", (part) => {
        data += part;
      });
      res.on("end", () => {
        if (res.statusCode !== 200) return reject(new Error(action + " refused by test fixture"));
        try {
          resolve(JSON.parse(data) as T);
        } catch (error) {
          reject(error);
        }
      });
    });
    req.on("error", reject);
    req.end(JSON.stringify(args));
  });
}

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args: unknown) => {
    if (command !== "auth_host_proof") throw new Error("Unexpected IPC " + command);
    return native(command, args);
  },
}));
vi.mock("@/api/deployment/api", () => ({ resolveAPIBase: () => fixture.api }));
vi.mock("@/features/account", async () => ({
  ...(await import("@/features/account/devices/host_transport")),
  ...(await import("@/features/account/devices/remote_control")),
}));
vi.mock("@/features/account/api/api", () => ({
  accountAPI: {
    devices: async () => ({
      devices: [
        {
          id: fixture.machine,
          name: "Studio",
          platform: "macos",
          online: true,
          remote_control: true,
          is_main: true,
        },
      ],
    }),
  },
}));
vi.mock("@/features/app-windows", () => ({
  useProfileWindowStore: { getState: () => ({ profile: { id: "profile" }, windowId: "window" }) },
  spaceWindow: () => ({ spaceId: space }),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => fixture.account,
  isSignedIn: () => true,
}));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => fixture.viewer,
}));
vi.mock("@/features/agents/engines/engines_api", () => ({
  folderName: (path: string) => path.split("/").at(-1),
}));
vi.mock("@/features/shortcuts", () => ({ claimShortcuts: () => () => {} }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: () => false }));
vi.mock("./open_target", () => ({}));
vi.mock("./TerminalContextMenu", () => ({}));
vi.mock("./TerminalFind", () => ({ useTerminalFind: () => ({}) }));
vi.mock("./TerminalCopyMode", () => ({}));
// Keep xterm's real parser, screen buffer and onData path. Only the DOM
// painting and size measurement require a windowed graphics environment.
vi.mock("@/shared/lib/terminal/xterm_loader", () => ({
  loadXterm: async () => {
    const { Terminal } = await import("@xterm/xterm");
    return {
      Terminal: class extends Terminal {
        override open(host: HTMLElement) {
          if (!this.options.disableStdin) view.current = this;
          host.getClientRects = () => [new DOMRect(0, 0, 3040, 3840)] as unknown as DOMRectList;
        }
        override focus() {}
        override attachCustomKeyEventHandler(handler: (event: KeyboardEvent) => boolean) {
          keys.set(this, handler);
          super.attachCustomKeyEventHandler(handler);
        }
        override write(data: string | Uint8Array, callback?: () => void) {
          if (!firstFrame.has(this)) firstFrame.set(this, [this.cols, this.rows]);
          writes.push(data.length);
          super.write(data, callback);
        }
      },
      FitAddon: class {
        private term?: InstanceType<typeof Terminal>;
        activate(term: InstanceType<typeof Terminal>) {
          this.term = term;
        }
        dispose() {}
        fit() {
          const grid = this.proposeDimensions();
          this.term?.resize(grid.cols, grid.rows);
        }
        // Supply only the measured bounds. The actual renderer must call fit
        // before xterm processes the first frame, including during reconnect.
        proposeDimensions() {
          if (this.term?.options.disableStdin) return { cols: 110, rows: 30 };
          return { cols: 380, rows: 240 };
        }
      },
    };
  },
}));

function visible(text: string) {
  const active = view.current?.buffer.active;
  if (!active) return false;
  for (let row = 0; row < active.length; row++) {
    if (active.getLine(row)?.translateToString(true).includes(text)) return true;
  }
  return false;
}

it.skipIf(!socketPath)(
  "reattaches the real desktop Herdr viewer through PostgreSQL without replaying a command",
  async () => {
    fixture = await native<Fixture>("bootstrap");
    if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(fixture.api))
      throw new Error("Expected an isolated server");
    const { default: PairedTerminal } = await import("./PairedTerminal");
    const { HerdrLaunchFrame } = await import("./HerdrLaunchFrame");
    const { TerminalConnectionCheck } = await import("./TerminalConnectionCheck");
    const { useRemoteDevicesStore, installRemoteControlRealtime } =
      await import("@/features/account/devices/remote_control");
    installRemoteControlRealtime();
    const outputFrames: string[] = [];
    const inputs: string[] = [];
    const opens: string[] = [];
    const attaches: string[] = [];
    const operations: string[] = [];
    let resized = 0;
    let hostArrivals = 0;
    let prematureControl = false;
    const ws = new Worker(resolve("src/tests/acceptance/fixtures/paired_socket.ts"), {
      workerData: { api: fixture.api, ticket: fixture.ticket },
      execArgv: [],
    });
    const ready = new Promise<void>((resolve, reject) => {
      ws.on("error", reject);
      ws.on("message", (message: string) => {
        const frame = JSON.parse(message);
        if (frame.type === "replay") {
          setRealtimeConnectionId(frame.connection_id);
          resolve();
        } else {
          if (
            frame.type === "device.presence" &&
            frame.device_id === fixture.machine &&
            frame.online === true
          )
            hostArrivals++;
          if (frame.type === "host.stream" && frame.data?.event === "snapshot") {
            outputFrames.push(frame.stream_id);
            if (frame.data.parts && frame.data.part < frame.data.parts - 1) {
              const host = document.querySelector('[data-testid="terminal-host"]');
              if (!host?.hasAttribute("inert")) prematureControl = true;
            }
          }
          dispatchRealtimeExtra(frame);
        }
      });
    });
    const scope = JSON.stringify([fixture.account, "profile", "window", null]);
    function View() {
      const [shell, select] = useState<PairedShell>();
      const [picking, setPicking] = useState(true);
      return (
        <TooltipProvider>
          <HerdrLaunchFrame portaled shells={false} picking={picking}>
            <PairedTerminal
              shell={shell}
              scope={scope}
              picking={picking}
              onPick={setPicking}
              onSelect={select}
            />
          </HerdrLaunchFrame>
        </TooltipProvider>
      );
    }
    const wait = { timeout: 12000 };
    function chord(term: Terminal, escape = false) {
      const handle = keys.get(term)!;
      return ["keydown", "keyup"].map((type) =>
        handle(
          new KeyboardEvent(type, {
            key: escape ? "Escape" : "b",
            code: escape ? "Escape" : "KeyB",
            ctrlKey: !escape,
            cancelable: true,
          }),
        ),
      );
    }
    async function help() {
      const term = view.current!;
      const first = inputs.length;
      expect(chord(term)).toEqual([false, false]);
      term.input("?");
      await waitFor(() => expect(visible("keybinds")).toBe(true), wait);
      expect(chord(term, true)).toEqual([false, false]);
      await waitFor(() => expect(visible("keybinds")).toBe(false), wait);
      await waitFor(() => {
        const data = inputs.slice(first).join("");
        expect(data).toContain("\x1b[98;5u\x1b[98;5:3u?");
        expect(data).toContain("\x1b[27;1u\x1b[27;1:3u");
      }, wait);
    }
    const button = async (name: string) => {
      const control = await screen.findByRole("button", { name }, wait);
      // Choosing or refreshing a computer also reloads the device store
      // in a microtask after the click handler returns.
      await act(async () => {
        fireEvent.click(control);
      });
    };
    try {
      await ready;
      setRealtimeSender((payload) => {
        const { op, args } = JSON.parse(payload);
        operations.push(op);
        if (op === "terminal.list") expect(args).toEqual({ scope: "personal" });
        if (op === "terminal.input") inputs.push(args.data);
        if (op === "terminal.open") {
          expect(Object.keys(args)).toEqual(["cols", "folder", "kind", "rows", "scope"]);
          expect([args.cols, args.rows]).toEqual([110, 30]);
          opens.push(args.folder);
        }
        if (op === "terminal.attach") attaches.push(args.id);
        if (op === "terminal.resize" && args.cols === 380 && args.rows === 240) resized++;
        ws.postMessage(payload);
        return true;
      });
      await useRemoteDevicesStore.getState().load();
      const probe = render(
        <TooltipProvider>
          <TerminalConnectionCheck
            scope={scope}
            machine={{ id: fixture.machine, name: "Studio" }}
          />
        </TooltipProvider>,
      );
      expect(operations).toEqual([]);
      await button("Check terminal on Studio");
      await screen.findByText("Connected", {}, wait);
      expect(screen.getByText("Available")).toBeTruthy();
      expect(document.body.textContent).not.toContain(fixture.folder);
      expect(operations).toEqual(["terminal.list"]);
      await button("Done");
      probe.unmount();
      const { container } = render(<View />);
      const stage = container.querySelector<HTMLElement>("[data-herdr-measure]")!;
      stage.getClientRects = () => [new DOMRect(0, 0, 880, 480)] as unknown as DOMRectList;
      await button("Studio");
      await button("Refresh projects and sessions");
      await screen.findByRole("button", { name: "Start Herdr" }, wait);
      expect(operations).toEqual(["terminal.list", "terminal.list", "terminal.list"]);
      await button("Start Herdr");
      await waitFor(() => expect(resized).toBeGreaterThan(0), wait);
      await waitFor(() => expect(view.current?.buffer.active.type).toBe("alternate"), wait);
      expect(firstFrame.get(view.current!)).toEqual([380, 240]);
      // The alternate-buffer escape can precede the first frame and the
      // fixture's /bin/sh prompt. Never retry uncertain shell input.
      await waitFor(() => {
        expect(writes.reduce((bytes, length) => bytes + length, 0)).toBeGreaterThan(1024);
        expect(visible("$") || visible("#")).toBe(true);
      }, wait);
      await help();
      const stripe = "\\033[31mA\\033[32mB".repeat(36);
      const command =
        "token=ALIVE; i=0; while [ $i -lt 210 ]; do for j in 1 2 3 4; do printf '" +
        stripe +
        "'; done; printf '\\033[m%d\\n' \"$i\"; i=$((i+1)); done; printf 'READY_%s\\n' \"$token\"\r";
      view.current!.input(command);
      await waitFor(() => expect(visible("READY_ALIVE")).toBe(true), wait);
      const previous = view.current;
      const beforeDisconnect = hostArrivals;
      await native("disconnect");
      await screen.findByRole("button", { name: "Try again" }, wait);
      // The relay can deliver stream_close before offline presence. Do not
      // mistake the previous connection's cached online bit for the new host.
      await waitFor(() => {
        expect(hostArrivals).toBeGreaterThan(beforeDisconnect);
        const host = useRemoteDevicesStore.getState().devices.find((d) => d.id === fixture.machine);
        expect(host).toMatchObject({ online: true, remote_control: true });
      }, wait);
      writes = [];
      await button("Try again");
      await waitFor(() => expect(view.current).not.toBe(previous), wait);
      await waitFor(() => {
        // Keep the transport, assembly and terminal parser checks distinct.
        // A failed reconnect should identify the first missing stage.
        expect(attaches).toHaveLength(2);
        expect(new Set(outputFrames).size).toBe(2);
        expect(outputFrames.length).toBeGreaterThan(200);
        expect(Math.max(...writes)).toBeGreaterThan(800000);
        expect(visible("READY_ALIVE")).toBe(true);
      }, wait);
      expect(firstFrame.get(view.current!)).toEqual([380, 240]);
      expect(prematureControl).toBe(false);
      expect(writes.filter((size) => size > 4096)).toHaveLength(1);
      const verify = "printf 'AGAIN_%s\\n' \"$token\"\r";
      view.current!.input(verify);
      await waitFor(() => expect(visible("AGAIN_ALIVE")).toBe(true), wait);
      await help();
      expect(
        inputs
          .join("")
          .split("\x1b")
          .some((part) => /^\[\?\d+u/.test(part)),
      ).toBe(false);
      expect(opens).toEqual([fixture.folder]);
      expect(attaches).toHaveLength(2);
      expect(attaches[0]).toBe(attaches[1]);
      // xterm focus and OSC replies may share a frame with typed input.
      // Neither command may be repeated during stream replacement.
      expect(inputs.join("").split(command)).toHaveLength(2);
      expect(inputs.join("").split(verify)).toHaveLength(2);
      await native("revoke");
      await screen.findByRole("button", { name: "Try again" }, wait);
      expect(chord(view.current!)).toEqual([true, true]);
      expect(visible("AFTER_REVOKE")).toBe(false);
      space = "other";
      await button("Try again");
      await screen.findByText(/Return to the original Personal workspace/, {}, wait);
      expect(attaches).toHaveLength(2);
      console.info(
        "Paired desktop restored",
        Math.max(...writes),
        "bytes into xterm from",
        outputFrames.length,
        "snapshot frames across two streams",
      );
    } finally {
      cleanup();
      await ws.terminate();
      setRealtimeSender(null);
      useRemoteDevicesStore.getState().reset();
      view.current = undefined;
      space = null;
    }
  },
  45000,
);
