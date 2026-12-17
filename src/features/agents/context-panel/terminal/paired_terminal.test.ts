import { beforeEach, expect, it, vi } from "vitest";
import {
  closePairedShell,
  connectPairedShell,
  inputChunks,
  isPairedHerdr,
  openPairedShell,
  pairedInventory,
} from "./paired_terminal";
import type { TerminalStreamEvent } from "@/features/account";

const api = vi.hoisted(() => ({
  request: vi.fn(),
  attach: vi.fn(),
  close: vi.fn(),
  write: vi.fn(),
  resize: vi.fn(),
  signedIn: true,
  space: null as string | null,
  online: true,
  account: "account",
}));
vi.mock("@/features/account", () => ({
  hostTransport: () => ({ request: api.request }),
  hostAttachTerminal: api.attach,
  hostTerminalInput: api.write,
  hostTerminalResize: api.resize,
  hostTerminalClose: api.close,
  useRemoteDevicesStore: {
    getState: () => ({ devices: [{ id: "device", online: api.online, remote_control: true }] }),
  },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => api.account,
  isSignedIn: () => api.signedIn,
}));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: api.space }),
  useProfileWindowStore: { getState: () => ({ profile: { id: "profile" }, windowId: "window" }) },
}));
const scope = JSON.stringify(["account", "profile", "window", null]);
const id = "tui-paired-" + "a".repeat(32) + "-" + "b".repeat(32);
const machine = { name: "Studio", id: "device" };
const folder = "/project";
const shell = { machine, scope, id, folder };
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(api, { account: "account", space: null, signedIn: true, online: true });
});

it("shows only the scoped computer's active project shells, never its old global inventory", async () => {
  api.request.mockResolvedValueOnce({ terminals: [{ id, folder, running: true }] });
  await expect(pairedInventory(scope, machine)).rejects.toThrow("Update Misty");
  api.request.mockResolvedValueOnce({
    scope: "personal",
    folders: [folder],
    terminals: [
      { id, folder, running: true },
      { id, folder: "/other", running: true },
      { id: "tui-private", folder, running: true },
      { id, folder, running: false },
    ],
  });
  expect(await pairedInventory(scope, machine)).toEqual({
    folders: [folder],
    shells: [shell],
    herdr: false,
  });
  expect(api.request).toHaveBeenLastCalledWith(machine.id, "terminal.list", { scope: "personal" });
  api.request.mockResolvedValueOnce({ id, folder, created: true, running: true });
  expect(await openPairedShell(scope, machine, folder)).toEqual(shell);
  expect(api.request).toHaveBeenLastCalledWith(machine.id, "terminal.open", {
    scope: "personal",
    folder,
  });
});

it("starts Herdr only in the selected paired project and rejects a plain-shell fallback", async () => {
  const herdrId = "tui-paired-" + "a".repeat(32) + "-herdr-" + "b".repeat(32);
  const paired = { ...shell, id: herdrId };
  expect(isPairedHerdr(id)).toBe(false);
  expect(isPairedHerdr(herdrId)).toBe(true);
  await expect(openPairedShell(scope, machine, "", true)).rejects.toThrow();
  expect(api.request).not.toHaveBeenCalled();
  api.request.mockResolvedValueOnce({
    scope: "personal",
    herdr: true,
    folders: [folder],
    terminals: [{ id: herdrId, folder, running: true }],
  });
  expect(await pairedInventory(scope, machine)).toEqual({
    folders: [folder],
    shells: [paired],
    herdr: true,
  });
  api.request.mockResolvedValueOnce({ id: herdrId, folder, created: true, running: true });
  const grid = { cols: 132, rows: 42 };
  const measured = { ...grid, pixels: { width: 1056, height: 672 } };
  expect(await openPairedShell(scope, machine, folder, true, measured)).toEqual(paired);
  expect(api.request).toHaveBeenLastCalledWith(machine.id, "terminal.open", {
    folder,
    kind: "herdr",
    ...grid,
    scope: "personal",
  });
  expect(JSON.stringify(api.request.mock.calls.at(-1)?.[2])).toBe(
    JSON.stringify({ cols: 132, folder, kind: "herdr", rows: 42, scope: "personal" }),
  );
  api.request.mockResolvedValueOnce({ id, folder, created: true, running: true });
  await expect(openPairedShell(scope, machine, folder, true)).rejects.toThrow();
  expect(api.attach).not.toHaveBeenCalled();
});

it("rejects a changed account, Space, offline computer or reserved local terminal before sending", async () => {
  api.space = "other";
  await expect(pairedInventory(scope, machine)).rejects.toThrow();
  api.space = null;
  api.account = "other";
  await expect(openPairedShell(scope, machine, folder)).rejects.toThrow();
  api.account = "account";
  api.online = false;
  await expect(closePairedShell(shell)).rejects.toThrow();
  api.online = true;
  await expect(closePairedShell({ ...shell, id: "tui-local" })).rejects.toThrow();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.request).not.toHaveBeenCalled();
});

it("streams exact terminal bytes, stops at sequence gaps and reconnects without launching again", async () => {
  const release = vi.fn();
  const write = vi.fn();
  const fail = vi.fn();
  let deliver!: (data: TerminalStreamEvent) => void;
  api.attach.mockImplementation(async (_device, _id, handlers) => {
    deliver = handlers.onData;
    deliver({ event: "snapshot", id, terminal_seq: 25, data: btoa("\x1b[?1049h") });
    return { initial: { id, folder, running: true }, close: release };
  });
  const viewer = connectPairedShell(shell, write, fail);
  await viewer.ready;
  expect(write).toHaveBeenCalledOnce();
  expect(Array.from(write.mock.calls[0]![0])).toEqual([...new TextEncoder().encode("\x1b[?1049h")]);
  expect(write.mock.calls[0]![1]).toBe(true);
  deliver({ event: "output", id, terminal_seq: 25, data: btoa("\xe4\xb8") });
  deliver({ event: "output", id, terminal_seq: 27, data: btoa("\xad") });
  expect(write).toHaveBeenLastCalledWith(Uint8Array.of(0xad), false);
  await viewer.input("\x02");
  expect(api.write).toHaveBeenCalledExactlyOnceWith(machine.id, id, "\x02");
  await viewer.resize(105, 36);
  expect(api.resize).toHaveBeenCalledExactlyOnceWith(machine.id, id, 105, 36);
  deliver({ event: "output", id, terminal_seq: 47, data: btoa("stale") });
  expect(fail).toHaveBeenCalledTimes(1);
  expect(release).toHaveBeenCalledTimes(1);
  expect(write).toHaveBeenCalledTimes(3);
  const next = connectPairedShell(shell, write, fail);
  await next.ready;
  expect(api.attach).toHaveBeenCalledTimes(2);
  expect(api.request).not.toHaveBeenCalled();
  next.release();
  expect(release).toHaveBeenCalledTimes(2);
  expect(api.close).not.toHaveBeenCalled();
});
it("holds the first frame until the device confirms the exact selected folder", async () => {
  const write = vi.fn();
  const release = vi.fn();
  api.attach.mockImplementation(async (_device, _id, handlers) => {
    handlers.onData({ event: "snapshot", id, terminal_seq: 0, data: btoa("secret") });
    return { initial: { id, folder: "/another", running: true }, close: release };
  });
  const viewer = connectPairedShell(shell, write, vi.fn());
  await expect(viewer.ready).rejects.toThrow();
  await expect(viewer.input("typed")).rejects.toThrow();
  await expect(viewer.resize(90, 25)).rejects.toThrow();
  expect(api.write).not.toHaveBeenCalled();
  expect(api.resize).not.toHaveBeenCalled();
  expect(write).not.toHaveBeenCalled();
  expect(release).toHaveBeenCalledOnce();
});
it("drops pending frames and input when a viewer leaves before attach completes", async () => {
  const write = vi.fn();
  const release = vi.fn();
  const interrupt = vi.fn();
  let finish!: () => void;
  api.attach.mockImplementation(async (_device, _id, handlers) => {
    handlers.onData({ event: "snapshot", id, terminal_seq: 1, data: btoa("first") });
    await new Promise<void>((resolve) => (finish = resolve));
    return { initial: { id, folder, running: true }, close: release };
  });
  const viewer = connectPairedShell(shell, write, interrupt);
  await expect(viewer.input("typed")).rejects.toThrow();
  await expect(viewer.resize(90, 25)).rejects.toThrow();
  viewer.release();
  finish();
  await expect(viewer.ready).rejects.toThrow();
  expect(release).toHaveBeenCalledOnce();
  expect(interrupt).not.toHaveBeenCalled();
  expect(write).not.toHaveBeenCalled();
  expect(api.write).not.toHaveBeenCalled();
  expect(api.resize).not.toHaveBeenCalled();
});

it("closes once if the first queued frame is corrupt", async () => {
  const close = vi.fn();
  const write = vi.fn();
  const interrupt = vi.fn();
  api.attach.mockImplementation(async (_device, _id, handlers) => {
    handlers.onData({ event: "snapshot", id, terminal_seq: -1, data: btoa("bad") });
    return { initial: { id, folder, running: true }, close };
  });
  const viewer = connectPairedShell(shell, write, interrupt);
  await expect(viewer.ready).rejects.toThrow();
  viewer.release();
  expect(close).toHaveBeenCalledOnce();
  expect(interrupt).toHaveBeenCalledOnce();
  expect(write).not.toHaveBeenCalled();
});
it("keeps UTF-8 paste intact and within the signed payload limit", () => {
  const input = "\r\x1b[2J🦑你好".repeat(1500);
  const chunks = [...inputChunks(input)];
  expect(chunks.join("")).toBe(input);
  for (const data of chunks)
    expect(new TextEncoder().encode(JSON.stringify({ id, data })).length).toBeLessThan(6144);
});

const start = {
  event: "snapshot" as const,
  id,
  terminal_seq: 80000,
  part: 0,
  parts: 2,
  data: btoa("a".repeat(4095) + "\xe4"),
};
const end = { ...start, part: 1, data: btoa("\xb8\xad") };

async function chunkedViewer() {
  const write = vi.fn();
  const close = vi.fn();
  const interrupt = vi.fn();
  let receive!: (event: TerminalStreamEvent) => void;
  api.attach.mockImplementation(async (_device, _id, handlers, options) => {
    expect(options).toEqual({ snapshotChunks: true });
    receive = handlers.onData;
    receive(start);
    return { initial: { id, folder, running: true }, close };
  });
  const viewer = connectPairedShell(shell, write, interrupt);
  await Promise.resolve();
  expect(write).not.toHaveBeenCalled();
  return { write, close, interrupt, receive, viewer };
}

it("resets once for a complete snapshot even when a UTF-8 character crosses frames", async () => {
  const { receive, write, interrupt, viewer } = await chunkedViewer();
  receive(end);
  await viewer.ready;
  expect(write).toHaveBeenCalledOnce();
  expect(write.mock.calls[0][1]).toBe(true);
  expect(new TextDecoder().decode(write.mock.calls[0][0])).toBe("a".repeat(4095) + "中");
  receive({ event: "output", id, terminal_seq: start.terminal_seq, data: btoa("!") });
  expect(write).toHaveBeenLastCalledWith(Uint8Array.of(33), false);
  expect(interrupt).not.toHaveBeenCalled();
  viewer.release();
});

it.each([
  ["duplicate", start],
  ["missing part", { ...end, part: 2 }],
  ["changed size", { ...end, parts: 3 }],
  ["changed cursor", { ...end, terminal_seq: start.terminal_seq + 1 }],
  ["changed terminal", { ...end, id: id + "x" }],
  ["empty", { ...end, data: "" }],
  ["oversized", { ...end, data: btoa("a".repeat(4097)) }],
  ["interleaved snapshot", { event: "snapshot", id, terminal_seq: 8, data: btoa("new") }],
  ["interleaved output", { event: "output", id, terminal_seq: 80000, data: btoa("!") }],
] as const)("discards an incomplete snapshot on %s", async (_case, frame) => {
  const { receive, write, close, interrupt, viewer } = await chunkedViewer();
  receive(frame);
  receive(end);
  await expect(viewer.ready).rejects.toThrow();
  expect(close).toHaveBeenCalledOnce();
  expect(interrupt).toHaveBeenCalledOnce();
  expect(write).not.toHaveBeenCalled();
});

it("rejects a claimed snapshot over 2 MiB before allocating a replay buffer", async () => {
  const close = vi.fn();
  const write = vi.fn();
  api.attach.mockImplementation(async (_device, _id, handlers) => {
    handlers.onData({ ...start, parts: 513 });
    return { initial: { id, folder, running: true }, close };
  });
  await expect(connectPairedShell(shell, write, vi.fn()).ready).rejects.toThrow();
  expect(close).toHaveBeenCalledOnce();
  expect(write).not.toHaveBeenCalled();
});

it("interrupts a stalled transfer but cancels that timeout when the viewer leaves", async () => {
  vi.useFakeTimers();
  try {
    const stale = await chunkedViewer();
    const detached = await chunkedViewer();
    detached.viewer.release();
    vi.advanceTimersByTime(16_000);
    stale.receive(end);
    await expect(stale.viewer.ready).rejects.toThrow();
    await expect(detached.viewer.ready).rejects.toThrow();
    expect(stale.interrupt).toHaveBeenCalledOnce();
    expect(stale.close).toHaveBeenCalledOnce();
    expect(stale.write).not.toHaveBeenCalled();
    expect(detached.interrupt).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});

it("assembles a full 2 MiB redraw with a single terminal reset and then accepts live output", async () => {
  const write = vi.fn();
  const interrupt = vi.fn();
  let receive!: (event: TerminalStreamEvent) => void;
  api.attach.mockImplementation(async (_device, _id, handlers) => {
    receive = handlers.onData;
    return { initial: { id, folder, running: true }, close: vi.fn() };
  });
  const viewer = connectPairedShell(shell, write, interrupt);
  await Promise.resolve();
  const packet = { ...start, parts: 512, data: btoa("T".repeat(4096)) };
  for (let part = 0; part < packet.parts; part++) receive({ ...packet, part });
  await viewer.ready;
  expect(write).toHaveBeenCalledOnce();
  expect(write.mock.calls[0][0]).toHaveLength(2097152);
  expect(write.mock.calls[0][1]).toBe(true);
  receive({ event: "output", id, terminal_seq: start.terminal_seq, data: btoa("!") });
  expect(write).toHaveBeenLastCalledWith(Uint8Array.of(33), false);
  expect(interrupt).not.toHaveBeenCalled();
  viewer.release();
});

it("keeps a paced redraw alive as long as each part arrives within the inactivity window", async () => {
  vi.useFakeTimers();
  try {
    const write = vi.fn();
    const interrupt = vi.fn();
    let receive!: (event: TerminalStreamEvent) => void;
    api.attach.mockImplementation(async (_device, _id, handlers) => {
      receive = handlers.onData;
      return { initial: { id, folder, running: true }, close: vi.fn() };
    });
    const viewer = connectPairedShell(shell, write, interrupt);
    await Promise.resolve();
    receive({ ...start, parts: 3 });
    vi.advanceTimersByTime(10_000);
    receive({ ...start, part: 1, parts: 3 });
    vi.advanceTimersByTime(10_000);
    receive({ ...end, part: 2, parts: 3 });
    await viewer.ready;
    vi.advanceTimersByTime(16_000);
    expect(write).toHaveBeenCalledOnce();
    expect(interrupt).not.toHaveBeenCalled();
    viewer.release();
  } finally {
    vi.useRealTimers();
  }
});

it("waits for the complete verified redraw before admitting input or resize on each connection", async () => {
  const first = await chunkedViewer();
  const usable = vi.fn();
  void first.viewer.ready.then(usable);
  await Promise.resolve();
  expect(usable).not.toHaveBeenCalled();
  await expect(first.viewer.input("too soon")).rejects.toThrow();
  await expect(first.viewer.resize(40, 20)).rejects.toThrow();
  expect(api.write).not.toHaveBeenCalled();
  expect(api.resize).not.toHaveBeenCalled();
  first.receive(end);
  await first.viewer.ready;
  expect(usable).toHaveBeenCalledOnce();
  await first.viewer.input("one");
  await first.viewer.resize(80, 24);
  first.viewer.release();
  const second = await chunkedViewer();
  first.receive(end);
  await expect(first.viewer.input("stale")).rejects.toThrow();
  await expect(second.viewer.input("early")).rejects.toThrow();
  expect(api.write.mock.calls).toEqual([[machine.id, id, "one"]]);
  second.receive(end);
  await second.viewer.ready;
  await second.viewer.input("two");
  expect(api.write.mock.calls).toEqual([
    [machine.id, id, "one"],
    [machine.id, id, "two"],
  ]);
  expect(api.resize).toHaveBeenCalledExactlyOnceWith(machine.id, id, 80, 24);
  second.viewer.release();
});

it("times out a missing initial snapshot and ignores distant frames from the old stream", async () => {
  vi.useFakeTimers();
  try {
    let receive!: (event: TerminalStreamEvent) => void;
    const close = vi.fn();
    const interrupt = vi.fn();
    const write = vi.fn();
    api.attach.mockImplementation(async (_device, _id, handlers) => {
      receive = handlers.onData;
      return { initial: { id, folder, running: true }, close };
    });
    const viewer = connectPairedShell(shell, write, interrupt);
    await Promise.resolve();
    vi.advanceTimersByTime(16_000);
    await expect(viewer.ready).rejects.toThrow();
    expect(close).toHaveBeenCalledOnce();
    expect(interrupt).toHaveBeenCalledOnce();
    receive(start);
    receive(end);
    expect(write).not.toHaveBeenCalled();
    await expect(viewer.input("stale")).rejects.toThrow();
    expect(api.write).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});
