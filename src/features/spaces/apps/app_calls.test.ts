import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  conversations: vi.fn(),
  stopWatching: vi.fn(),
  watch: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", () => ({ spacesAPI: { conversations: mocks.conversations } }));
vi.mock("@/features/spaces/list/voice_presence", async () => {
  const { create } = await import("zustand");
  return {
    useVoicePresence: create(() => ({ bySpace: {} as Record<string, Record<string, string[]>> })),
    watchVoicePresence: mocks.watch,
  };
});

import { useVoicePresence } from "@/features/spaces/list/voice_presence";
import { appCallsHost, createAppCalls, type WindowCall } from "./app_calls";

const SPACE = "space-1";

function windowCalls(start: WindowCall | null = null) {
  let current = start;
  const listeners = new Set<() => void>();
  const host = {
    current: () => current,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    join: vi.fn(async () => {}),
    leave: vi.fn(),
    setMuted: vi.fn(),
    set(next: WindowCall | null) {
      current = next;
      for (const listener of [...listeners]) listener();
    },
    listening: () => listeners.size,
  };
  appCallsHost.provide(host);
  return host;
}

beforeEach(() => {
  mocks.conversations.mockReset();
  mocks.conversations.mockResolvedValue({
    conversations: [
      { id: "general", title: "General", kind: "text" },
      { id: "lounge", title: "Lounge", kind: "voice" },
      { id: "stage", title: "Stage", kind: "voice" },
    ],
  });
  mocks.watch.mockReset();
  mocks.watch.mockReturnValue(mocks.stopWatching);
  useVoicePresence.setState({ bySpace: {} });
});

afterEach(() => {
  appCallsHost.provide(undefined as never);
  vi.useRealTimers();
});

describe("joining calls", () => {
  it("says calls aren't here without a window to hold them", async () => {
    const calls = createAppCalls(SPACE);
    await expect(calls.calls["calls.leave"]()).rejects.toMatchObject({ code: "unsupported" });
  });

  it("joins a voice channel muted and waits until the call is live", async () => {
    const host = windowCalls();
    host.join.mockImplementation(async () => {
      host.set({ spaceId: SPACE, channelId: "lounge", micOn: false, live: false });
    });
    const calls = createAppCalls(SPACE);
    const joined = calls.calls["calls.join"]({ channel_id: "lounge" });
    await vi.waitFor(() => expect(host.join).toHaveBeenCalled());
    let done = false;
    void joined.then(() => (done = true));
    await Promise.resolve();
    expect(done).toBe(false);
    host.set({ spaceId: SPACE, channelId: "lounge", micOn: false, live: true });
    await joined;
    expect(host.join).toHaveBeenCalledWith(
      { spaceId: SPACE, channelId: "lounge", name: "Lounge" },
      { muted: true },
    );
    expect(host.listening()).toBe(0);
  });

  it("doesn't join a call it is already in", async () => {
    const host = windowCalls({ spaceId: SPACE, channelId: "lounge", micOn: true });
    await createAppCalls(SPACE).calls["calls.join"]({ channel_id: "lounge" });
    expect(host.join).not.toHaveBeenCalled();
  });

  it("refuses a channel that isn't a voice channel here", async () => {
    windowCalls();
    const calls = createAppCalls(SPACE);
    await expect(calls.calls["calls.join"]({ channel_id: "general" })).rejects.toMatchObject({
      code: "not_found",
    });
    await expect(calls.calls["calls.join"]({})).rejects.toMatchObject({ code: "not_found" });
  });

  it("says the join failed when the window ends up elsewhere", async () => {
    const host = windowCalls();
    host.join.mockImplementation(async () => {
      host.set({ spaceId: SPACE, channelId: "stage", micOn: false });
    });
    await expect(
      createAppCalls(SPACE).calls["calls.join"]({ channel_id: "lounge" }),
    ).rejects.toThrow("Couldn’t join the voice channel.");
  });

  it("gives up when the call never goes live", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const host = windowCalls();
    host.join.mockImplementation(async () => {
      host.set({ spaceId: SPACE, channelId: "lounge", micOn: false, live: false });
    });
    const joined = createAppCalls(SPACE)
      .calls["calls.join"]({ channel_id: "lounge" })
      .catch((error: Error) => error.message);
    await vi.advanceTimersByTimeAsync(20_001);
    await expect(joined).resolves.toBe("Couldn’t join the voice channel in time. Try again.");
  });
});

describe("leaving and muting", () => {
  it("leaves and mutes only a call in this Space", async () => {
    const host = windowCalls({ spaceId: "space-2", channelId: "x", micOn: true });
    const calls = createAppCalls(SPACE);
    await calls.calls["calls.leave"]();
    await calls.calls["calls.mute"]({ muted: true });
    expect(host.leave).not.toHaveBeenCalled();
    expect(host.setMuted).not.toHaveBeenCalled();
    host.set({ spaceId: SPACE, channelId: "lounge", micOn: true });
    await calls.calls["calls.mute"]({ muted: true });
    await calls.calls["calls.mute"]({});
    await calls.calls["calls.leave"]();
    expect(host.setMuted.mock.calls).toEqual([[true], [false]]);
    expect(host.leave).toHaveBeenCalledOnce();
  });
});

describe("watching calls", () => {
  it("lists the voice channels and who is in each, as people come and go", async () => {
    const calls = createAppCalls(SPACE);
    const seen: unknown[] = [];
    useVoicePresence.setState({ bySpace: { [SPACE]: { lounge: ["ana"] } } });
    const stop = calls.watchChannels((data) => seen.push(data));
    await vi.waitFor(() => expect(seen).toHaveLength(1));
    expect(seen[0]).toEqual([
      { channel_id: "lounge", name: "Lounge", people: ["ana"] },
      { channel_id: "stage", name: "Stage", people: [] },
    ]);
    useVoicePresence.setState({ bySpace: { [SPACE]: { stage: ["ben"] } } });
    expect(seen).toHaveLength(2);
    expect(mocks.watch).toHaveBeenCalledWith(SPACE);
    stop();
    expect(mocks.stopWatching).toHaveBeenCalled();
    useVoicePresence.setState({ bySpace: {} });
    expect(seen).toHaveLength(2);
  });

  it("sends an empty list when the channels can't load", async () => {
    mocks.conversations.mockRejectedValue(new Error("offline"));
    const seen: unknown[] = [];
    createAppCalls(SPACE).watchChannels((data) => seen.push(data));
    await vi.waitFor(() => expect(seen).toEqual([[]]));
  });

  it("follows the window's call in this Space", () => {
    const host = windowCalls();
    const seen: unknown[] = [];
    const stop = createAppCalls(SPACE).watchCurrent((data) => seen.push(data));
    host.set({ spaceId: SPACE, channelId: "lounge", micOn: false });
    host.set({ spaceId: SPACE, channelId: "lounge", micOn: false });
    host.set({ spaceId: SPACE, channelId: "lounge", micOn: true });
    host.set({ spaceId: "space-2", channelId: "x", micOn: true });
    stop();
    expect(seen).toEqual([
      { channel_id: null, mic_on: false },
      { channel_id: "lounge", mic_on: false },
      { channel_id: "lounge", mic_on: true },
      { channel_id: null, mic_on: false },
    ]);
  });
});
