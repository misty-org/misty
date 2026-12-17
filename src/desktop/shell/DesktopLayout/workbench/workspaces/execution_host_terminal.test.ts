import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  addLocalRepository,
  removeLocalRepository,
} from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import {
  closeExecutionHostTerminal,
  connectSshBridgePeer,
  createExecutionPeerConnector,
  encodePairedTarget,
  openExecutionHostTerminal,
  parsePairedTarget,
  resolveExecutionHostId,
} from "./execution_host_terminal";

const invokeMock = vi.fn();
const listenHandlers = new Map<string, (event: { payload: unknown }) => void>();
const unlistenSpies: Array<ReturnType<typeof vi.fn>> = [];

vi.mock("@/native/invoke", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: vi.fn(async (event: string, cb: (ev: { payload: unknown }) => void) => {
      listenHandlers.set(event, cb);
      const unlisten = vi.fn(() => {
        if (listenHandlers.get(event) === cb) listenHandlers.delete(event);
      });
      unlistenSpies.push(unlisten);
      return unlisten;
    }),
  }),
}));

const openPairedShellMock = vi.fn();
const connectPairedShellMock = vi.fn();
const closePairedShellMock = vi.fn();

vi.mock("@/features/agents", async () => {
  const actual = await vi.importActual<typeof import("@/features/agents")>("@/features/agents");
  return {
    ...actual,
    openPairedShell: (...args: unknown[]) => openPairedShellMock(...args),
    connectPairedShell: (...args: unknown[]) => connectPairedShellMock(...args),
    closePairedShell: (...args: unknown[]) => closePairedShellMock(...args),
  };
});

const devicesState = {
  devices: [] as Array<{
    id: string;
    name?: string | null;
    platform?: string | null;
    online?: boolean;
    remote_control?: boolean;
  }>,
  load: vi.fn(async () => {}),
};

vi.mock("@/features/account", () => ({
  computerDevicesOf: (list: typeof devicesState.devices) => list,
  useRemoteDevicesStore: {
    getState: () => devicesState,
  },
}));

describe("execution_host_terminal", () => {
  const scope = "test-exec-host-scope";
  const createdIds: string[] = [];

  beforeEach(() => {
    invokeMock.mockReset();
    openPairedShellMock.mockReset();
    connectPairedShellMock.mockReset();
    closePairedShellMock.mockReset();
    listenHandlers.clear();
    unlistenSpies.length = 0;
    devicesState.devices = [];
    devicesState.load.mockClear();
  });

  afterEach(() => {
    for (const id of createdIds.splice(0)) {
      removeLocalRepository(scope, id);
    }
  });

  it("resolves exact and nested worktree executionHostId from repository registry", () => {
    const parent = addLocalRepository(scope, {
      path: "/Users/alice/code/misty",
      executionHostId: "ssh:buildbox",
    });
    const nested = addLocalRepository(scope, {
      path: "/Users/alice/code/misty/subrepo",
      executionHostId: "device:mac-studio",
    });
    if (parent) createdIds.push(parent.id);
    if (nested) createdIds.push(nested.id);

    expect(resolveExecutionHostId(scope, "/Users/alice/code/misty")).toBe("ssh:buildbox");
    expect(resolveExecutionHostId(scope, "/Users/alice/code/misty/.worktrees/feat-1")).toBe(
      "ssh:buildbox",
    );
    expect(resolveExecutionHostId(scope, "/Users/alice/code/misty/subrepo/pkg")).toBe(
      "device:mac-studio",
    );
    expect(resolveExecutionHostId(scope, "/Users/alice/other")).toBe("local");
    expect(resolveExecutionHostId(scope, undefined)).toBe("local");
  });

  it("routes ssh:<name> terminals through host_remote_attach and bridge RPCs", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "host_remote_attach") {
        return {
          id: "bridge-buildbox-1",
          name: "buildbox",
          target: "dev@buildbox",
          command: "misty-agents host bridge",
          folder: "/srv/app",
          bridged: true,
          session: "default",
        };
      }
      if (cmd === "host_terminal_read") return "welcome\r\n";
      return undefined;
    });

    const opened = await openExecutionHostTerminal(scope, "ssh:buildbox", "/srv/app");
    expect(opened).toEqual({ id: "bridge-buildbox-1", title: "SSH: buildbox" });
    expect(invokeMock).toHaveBeenCalledWith("host_remote_attach", {
      name: "buildbox",
      folder: "/srv/app",
      cols: 100,
      rows: 30,
      useBridge: true,
    });

    const writes: Array<{ text: string; reset: boolean }> = [];
    const interrupt = vi.fn();
    const decoder = new TextDecoder();
    const peer = connectSshBridgePeer(
      opened.id,
      (bytes, reset) => writes.push({ text: decoder.decode(bytes), reset }),
      interrupt,
    );
    await peer.ready;
    expect(writes).toEqual([{ text: "welcome\r\n", reset: true }]);

    listenHandlers.get("misty://terminal-output")?.({
      payload: [{ id: opened.id, data: "ls\r\n" }],
    });
    expect(writes[1]).toEqual({ text: "ls\r\n", reset: false });

    await peer.input("pwd\n");
    expect(invokeMock).toHaveBeenCalledWith("host_remote_terminal_write", {
      id: opened.id,
      data: "pwd\n",
    });

    await peer.resize(120, 40);
    expect(invokeMock).toHaveBeenCalledWith("host_remote_terminal_resize", {
      id: opened.id,
      cols: 120,
      rows: 40,
    });

    listenHandlers.get("misty://terminal-closed")?.({ payload: { id: opened.id } });
    expect(interrupt).toHaveBeenCalledTimes(1);
    expect(unlistenSpies).toHaveLength(2);
    expect(unlistenSpies[0]).toHaveBeenCalled();

    closeExecutionHostTerminal(scope, opened.id);
    expect(invokeMock).toHaveBeenCalledWith("host_remote_terminal_close", { id: opened.id });
  });

  it("routes device:<id> terminals through paired_terminal and rejects offline computers", async () => {
    devicesState.devices = [
      { id: "dev-offline", name: "Offline Mac", online: false, remote_control: true },
      { id: "dev-online", name: "Studio", online: true, remote_control: true },
    ];

    await expect(
      openExecutionHostTerminal(scope, "device:dev-offline", "/Users/alice/app"),
    ).rejects.toThrow("offline");

    const pairedId = "tui-paired-0123456789abcdef0123456789abcdef-0123456789abcdef0123456789abcdef";
    openPairedShellMock.mockResolvedValue({
      scope,
      machine: { id: "dev-online", name: "Studio" },
      id: pairedId,
      folder: "/Users/alice/app",
    });

    const opened = await openExecutionHostTerminal(scope, "device:dev-online", "/Users/alice/app");
    expect(opened.title).toBe("Studio");
    const parsed = parsePairedTarget(opened.id);
    expect(parsed).toEqual({
      machineId: "dev-online",
      id: pairedId,
      folder: "/Users/alice/app",
    });
    expect(
      encodePairedTarget({
        machine: { id: "dev-online", name: "Studio" },
        id: pairedId,
        folder: "/Users/alice/app",
      }),
    ).toBe(opened.id);

    const fakePeer = {
      ready: Promise.resolve(),
      release: vi.fn(),
      resize: vi.fn(),
      input: vi.fn(),
    };
    connectPairedShellMock.mockReturnValue(fakePeer);
    const connector = createExecutionPeerConnector(scope, opened.id);
    expect(connector).not.toBeNull();
    connector?.connectPeer(vi.fn(), vi.fn());
    expect(connectPairedShellMock).toHaveBeenCalledWith(
      {
        scope,
        machine: { id: "dev-online", name: "Studio" },
        id: pairedId,
        folder: "/Users/alice/app",
      },
      expect.any(Function),
      expect.any(Function),
    );

    closePairedShellMock.mockResolvedValue(undefined);
    closeExecutionHostTerminal(scope, opened.id);
    expect(closePairedShellMock).toHaveBeenCalledTimes(1);
  });
});
