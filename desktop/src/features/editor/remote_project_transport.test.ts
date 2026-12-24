import { beforeEach, expect, it, vi } from "vitest";
import type * as Account from "@/features/account";

const relay = vi.hoisted(() => ({ request: vi.fn(), stream: vi.fn(), native: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: relay.native }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/account", async (original) => ({
  ...(await original<typeof Account>()),
  sendHostRequest: relay.request,
  openHostStream: relay.stream,
}));

import { Refused } from "@misty/work/host/refused";
import { useRemoteDevicesStore } from "@/features/account";
import { createProjectAccess } from "./project_access";
import {
  connectSsh,
  isOfflineError,
  onDeviceLspEvent,
  RELAY_CHUNK_BYTES,
  sendDeviceLspMessages,
  sendDeviceLspStart,
  sendDeviceLspStop,
  sendDeviceProjectCall,
  splitPayloadChunks,
  useSshHealthStore,
} from "./remote_project_transport";

const device = {
  id: "mac",
  name: "Studio Mac",
  platform: "macos",
  online: true,
  remote_control: true,
  main: false,
  last_seen_at: "",
};

/** What the other computer has received, with the parts of large requests put back together. */
function farSide(answer: (op: string, args: Record<string, never>) => unknown) {
  const parts = new Map<string, string[]>();
  const heard: { op: string; text: string }[] = [];
  relay.request.mockImplementation(async (_: string, op: string, args: Record<string, never>) => {
    expect(JSON.stringify(args).length).toBeLessThanOrEqual(12 * 1024);
    if (op === "project.part") {
      const { transfer_id, index, total, chunk } = args as Record<string, never>;
      const kept = parts.get(transfer_id) ?? Array<string>(total).fill("");
      kept[index] = chunk;
      parts.set(transfer_id, kept);
      return {};
    }
    const whole = parts.get(args.transfer_id)?.join("");
    heard.push({ op, text: whole ?? args.request_json ?? JSON.stringify(args.messages) });
    return answer(op, args);
  });
  return heard;
}

beforeEach(() => {
  vi.resetAllMocks();
  useRemoteDevicesStore.setState({ devices: [device], loaded: true });
  useSshHealthStore.setState({ remotes: new Map() });
});

it("sends a large save in parts that each fit in one request", async () => {
  const content = 'const line = "🚀 <b>hello</b> \\ 世界";\n\t'.repeat(3000);
  const request = { op: "writeFile", relative: "a.ts", expected: null, content } as const;
  for (const chunk of splitPayloadChunks(content))
    expect(new TextEncoder().encode(JSON.stringify(chunk)).length).toBeLessThanOrEqual(
      RELAY_CHUNK_BYTES + 2,
    );
  const heard = farSide(() => ({ response: { kind: "ok" } }));
  // The server asks for a pause once, and the save goes on after it.
  relay.request.mockRejectedValueOnce(new Refused("Too many requests.", "rate_limited"));
  await expect(sendDeviceProjectCall("mac", "/work", request)).resolves.toEqual({ kind: "ok" });
  expect(heard).toEqual([{ op: "project.call", text: JSON.stringify(request) }]);
});

it("waits for slow work on the same computer", async () => {
  relay.request
    .mockResolvedValueOnce({ stillWorking: "w1" })
    .mockResolvedValueOnce({ stillWorking: "w1" })
    .mockResolvedValueOnce({ response: { kind: "ok" } });
  await sendDeviceProjectCall("mac", "/work", { op: "gitFetch" });
  expect(relay.request.mock.calls.map(([to, op]) => [to, op])).toEqual([
    ["mac", "project.call"],
    ["mac", "app.wait"],
    ["mac", "app.wait"],
  ]);
});

it("counts a computer as offline only when it can't be reached", async () => {
  const fails = async (error: unknown) => {
    relay.request.mockRejectedValueOnce(error);
    return sendDeviceProjectCall("mac", "/work", { op: "gitStatus" }).catch((why) => why);
  };
  expect(isOfflineError(await fails(new Refused("Asleep.", "unavailable")))).toBe(true);
  for (const error of [
    new Error("That device did not answer in time."),
    new Refused("The command timed out while it was offline.", "failed"),
  ])
    expect(isOfflineError(await fails(error))).toBe(false);
  expect((await fails(new Refused("no", "folder_not_open"))).message).toContain("Link it in Misty");
  useRemoteDevicesStore.setState({ devices: [{ ...device, online: false }] });
  relay.request.mockClear();
  const offline = sendDeviceProjectCall("mac", "/work", { op: "gitStatus" });
  await expect(offline).rejects.toThrow("Studio Mac is offline");
  expect(relay.request).not.toHaveBeenCalled();
});

it("hears code help as it happens, and starts anew after the connection was lost", async () => {
  const events: unknown[] = [];
  onDeviceLspEvent((key, event) => events.push([key, event]));
  const close = vi.fn();
  relay.stream.mockResolvedValue({ initial: {}, streamId: "s1", close });
  const heard = farSide(() => ({ state: "running" }));
  await sendDeviceLspStart("mac", "/work", "go", true);
  expect(relay.request).toHaveBeenCalledWith("mac", "project.lsp.start", {
    stream_id: "s1",
    language: "go",
    allow: true,
  });
  const large = "x".repeat(30_000);
  await sendDeviceLspMessages("mac", "/work", "go", ["one", "two", large, "three"]);
  expect(heard.slice(1).map(({ text }) => text)).toEqual(['["one","two"]', large, '["three"]']);

  const { onData, onClose } = relay.stream.mock.calls[0]![3];
  const message = { kind: "message", root: "/work", language: "go", payload: "{}" };
  onData({ event: "lsp", lsp: message });
  onClose("disconnected");
  expect(events).toEqual([
    ["device:mac:/work", message],
    ["device:mac:/work", expect.objectContaining({ state: "stopped", detail: "connection_lost" })],
  ]);
  await sendDeviceLspStart("mac", "/work", "go", true);
  expect(relay.stream).toHaveBeenCalledTimes(2);
  await sendDeviceLspStop("mac", "/work", "go");
  expect(close).toHaveBeenCalledOnce();
});

it("tells a lost SSH connection from a server that isn't set up or said no", async () => {
  const access = createProjectAccess({ kind: "ssh", account: "", remote: "box", root: "/srv" });
  const health = () => useSshHealthStore.getState().remotes.get("box");
  relay.native.mockRejectedValueOnce("ssh_offline: The connection to box was lost.");
  expect(isOfflineError(await access.listDir().catch((error) => error))).toBe(true);
  expect(health()).toEqual({ online: false });
  relay.native.mockRejectedValueOnce("fatal: unable to access: Operation timed out");
  expect(isOfflineError(await access.gitPull().catch((error) => error))).toBe(false);

  const probe = { reachable: true, hostInstalled: false };
  relay.native
    .mockRejectedValueOnce("host_not_ready: Set it up first.")
    .mockResolvedValueOnce(probe);
  await connectSsh("box");
  expect(health()).toMatchObject({ online: false, problem: { code: "host_not_ready" }, probe });
  relay.native.mockResolvedValue(undefined);
  await connectSsh("box");
  expect(health()).toEqual({ online: true });
});

it("believes what a language server says over an answer that was given before it", async () => {
  let onData!: (message: unknown) => void;
  relay.stream.mockImplementation(async (...args: unknown[]) => {
    onData = (args.at(-1) as { onData: typeof onData }).onData;
    return { streamId: "s9", close: vi.fn() };
  });
  const status = { language: "go", binary: "/bin/gopls", installHint: null, canInstall: true };
  relay.request.mockImplementation(async (_: string, op: string) => {
    if (op !== "project.lsp.start") return {};
    onData({
      event: "lsp",
      lsp: { kind: "status", root: "/quick", language: "go", state: "running", detail: null },
    });
    return { ...status, state: "starting", detail: null };
  });
  await expect(sendDeviceLspStart("mac", "/quick", "go", true)).resolves.toEqual({
    ...status,
    state: "running",
    detail: null,
  });
});
