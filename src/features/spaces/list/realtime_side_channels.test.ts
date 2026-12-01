import { afterEach, describe, expect, it, vi } from "vitest";
import { coalescedReload, coalescedReloadPending, resetCoalescedReloads } from "./coalesced_reload";
import {
  dispatchRealtimeExtra,
  onRealtimeMessage,
  onRealtimeOpen,
  sendRealtimeMessage,
  setRealtimeSender,
} from "./realtime_extras";
import { spaceTypingScopeKey } from "./realtime_types";
import {
  clearVoicePresence,
  resetVoicePresence,
  useVoicePresence,
  voiceChannelOf,
  watchVoicePresence,
} from "./voice_presence";

describe("realtime side channels", () => {
  afterEach(() => {
    setRealtimeSender(null);
    resetVoicePresence();
  });

  it("sends nothing while no socket is open", () => {
    expect(sendRealtimeMessage({ type: "x" })).toBe(false);
  });

  it("sends through the open socket and tells open listeners", () => {
    const sent: string[] = [];
    const opened = vi.fn();
    const off = onRealtimeOpen(opened);
    setRealtimeSender((payload) => {
      sent.push(payload);
      return true;
    });
    off();
    setRealtimeSender((payload) => Boolean(sent.push(payload)));
    expect(opened).toHaveBeenCalledTimes(1);
    expect(sendRealtimeMessage({ type: "x", n: 1 })).toBe(true);
    expect(JSON.parse(sent.at(-1)!)).toEqual({ type: "x", n: 1 });
  });

  it("only dispatches messages someone listens for", () => {
    expect(dispatchRealtimeExtra({ type: "nobody" })).toBe(false);
    expect(dispatchRealtimeExtra({ type: 4 })).toBe(false);
  });

  it("keys typing by Space and conversation", () => {
    expect(spaceTypingScopeKey("s", "c")).toBe('["s","c"]');
  });

  it("knows who is in which voice channel", () => {
    dispatchRealtimeExtra({
      type: "voice",
      space_id: "s1",
      channels: [
        { channel_id: "v1", people: [{ user_id: "u1" }, { user_id: 7 }] },
        { channel_id: 3, people: [] },
        { channel_id: "v2" },
      ],
    } as never);
    expect(useVoicePresence.getState().bySpace.s1).toEqual({ v1: ["u1"] });
    expect(voiceChannelOf(useVoicePresence.getState(), "s1", "u1")).toBe("v1");
    expect(voiceChannelOf(useVoicePresence.getState(), "s1", "u9")).toBeUndefined();
    expect(voiceChannelOf(useVoicePresence.getState(), "s2", "u1")).toBeUndefined();
    dispatchRealtimeExtra({ type: "voice", space_id: "", channels: [] } as never);
    dispatchRealtimeExtra({ type: "voice", space_id: "s3" } as never);
    expect(Object.keys(useVoicePresence.getState().bySpace)).toEqual(["s1"]);
    clearVoicePresence();
    expect(useVoicePresence.getState().bySpace).toEqual({});
  });

  it("asks for voice channels of each Space still watched when a socket opens", () => {
    const sent: unknown[] = [];
    const first = watchVoicePresence("s1");
    const second = watchVoicePresence("s1");
    const other = watchVoicePresence("s2");
    first();
    other();
    setRealtimeSender((payload) => Boolean(sent.push(JSON.parse(payload))));
    expect(sent).toEqual([{ type: "voice.sync", space_id: "s1" }]);
    second();
    resetVoicePresence();
    second();
  });
});

describe("coalesced reloads", () => {
  afterEach(() => resetCoalescedReloads());

  it("runs one reload at a time and one more after it", async () => {
    let finish: () => void = () => {};
    const run = vi.fn(() => new Promise<void>((done) => (finish = done)));
    const first = coalescedReload("k", run);
    const second = coalescedReload("k", run);
    const third = coalescedReload("k", run);
    expect(second).toBe(third);
    expect(run).toHaveBeenCalledTimes(1);
    expect(coalescedReloadPending("k")).toBe(true);
    finish();
    await first;
    await Promise.resolve();
    await Promise.resolve();
    expect(run).toHaveBeenCalledTimes(2);
    finish();
    await second;
    await Promise.resolve();
    expect(coalescedReloadPending("k")).toBe(false);
  });

  it("passes on a reload that throws, and runs the next one anyway", async () => {
    const thrown = coalescedReload("bad", () => {
      throw new Error("boom");
    });
    const next = coalescedReload("bad", async () => "ok");
    await expect(thrown).rejects.toThrow("boom");
    await expect(next).resolves.toBeUndefined();
  });
});
