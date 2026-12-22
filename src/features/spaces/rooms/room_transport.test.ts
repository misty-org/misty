import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  apiBase: "https://one.test",
  invoke: vi.fn(),
  opened: [] as {
    request: Record<string, unknown>;
    events: Record<string, (...args: unknown[]) => void>;
    close: ReturnType<typeof vi.fn>;
  }[],
  tokens: [] as ((options?: { fresh?: boolean }) => Promise<string>)[],
  requestTransport: vi.fn(() => ({ read: vi.fn(), write: vi.fn() })),
}));

vi.mock("@/api/deployment/api", () => ({ resolveAPIBase: async () => mocks.apiBase }));
vi.mock("@/api/deployment/collab_address", () => ({
  collabAddress: async (base: string) => `${base.replace("https", "wss")}/collab`,
}));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@misty/runtime", async (original) => ({
  ...(await original<object>()),
  webSocketTransport: (options: { token: (options?: { fresh?: boolean }) => Promise<string> }) => {
    mocks.tokens.push(options.token);
    return {
      open(request: Record<string, unknown>, events: Record<string, (...args: unknown[]) => void>) {
        const close = vi.fn();
        mocks.opened.push({ request, events, close });
        return { sendBinary: vi.fn(), sendText: vi.fn(), close };
      },
    };
  },
  requestTransport: mocks.requestTransport,
}));

import { CLOSE_CODES } from "@misty/runtime";
import { roomTransport } from "./room_transport";

let base = 0;

beforeEach(() => {
  base += 1;
  mocks.apiBase = `https://server-${base}.test`;
  mocks.opened.length = 0;
  mocks.tokens.length = 0;
  mocks.invoke.mockReset();
});

function eventsSpy() {
  return { opened: vi.fn(), binary: vi.fn(), text: vi.fn(), closed: vi.fn() };
}

describe("roomTransport", () => {
  it("needs a server to open rooms on", async () => {
    mocks.apiBase = "";
    await expect(roomTransport()).rejects.toMatchObject({ code: "closed" });
  });

  it("keeps one transport per server", async () => {
    const first = await roomTransport();
    expect(await roomTransport()).toBe(first);
    expect(mocks.requestTransport).toHaveBeenCalledWith(
      expect.objectContaining({ url: `wss://server-${base}.test/collab` }),
    );
  });

  it("asks native code for a room token, fresh when told to", async () => {
    await roomTransport();
    const token = mocks.tokens[0]!;
    mocks.invoke.mockResolvedValue("token-1");
    await expect(token({ fresh: true })).resolves.toBe("token-1");
    expect(mocks.invoke).toHaveBeenCalledWith("auth_room_ticket", {
      apiBase: mocks.apiBase,
      fresh: true,
    });
    mocks.invoke.mockRejectedValueOnce("signed_out");
    await expect(token()).rejects.toMatchObject({ code: "permission_denied" });
    mocks.invoke.mockRejectedValueOnce(new Error("keychain"));
    await expect(token()).rejects.toThrow("keychain");
  });

  it("tries once more with a fresh token when the room refuses it before letting it in", async () => {
    const transport = await roomTransport();
    const events = eventsSpy();
    const link = transport.open({ space: "s", key: "k", options: {} }, events);
    mocks.opened[0]!.events.closed!(CLOSE_CODES.unauthorized, "expired");
    expect(mocks.opened).toHaveLength(2);
    expect(mocks.opened[1]!.request).toMatchObject({ fresh: true });
    mocks.opened[1]!.events.opened!({ room: 1 });
    mocks.opened[1]!.events.binary!(new Uint8Array([1]));
    mocks.opened[1]!.events.text!({ type: "hi" });
    mocks.opened[1]!.events.closed!(CLOSE_CODES.unauthorized, "again");
    expect(events.opened).toHaveBeenCalledWith({ room: 1 });
    expect(events.binary).toHaveBeenCalledOnce();
    expect(events.text).toHaveBeenCalledWith({ type: "hi" });
    expect(events.closed).toHaveBeenCalledWith(CLOSE_CODES.unauthorized, "again");
    expect(mocks.opened).toHaveLength(2);
    link.sendText({ a: 1 });
    link.sendBinary(new Uint8Array([2]));
    link.close();
    link.close();
    expect(mocks.opened[1]!.close).toHaveBeenCalledOnce();
  });

  it("passes on a second refusal and stays quiet once closed", async () => {
    const transport = await roomTransport();
    const events = eventsSpy();
    const link = transport.open({ space: "s", key: "k", options: {}, fresh: true }, events);
    mocks.opened[0]!.events.closed!(CLOSE_CODES.unauthorized, "no");
    expect(events.closed).toHaveBeenCalledOnce();
    const second = eventsSpy();
    const other = transport.open({ space: "s", key: "k2", options: {} }, second);
    other.close();
    const inner = mocks.opened[1]!.events;
    inner.opened!({});
    inner.binary!(new Uint8Array());
    inner.text!({});
    inner.closed!(1000, "");
    expect(Object.values(second).every((fn) => fn.mock.calls.length === 0)).toBe(true);
    link.close();
  });
});
