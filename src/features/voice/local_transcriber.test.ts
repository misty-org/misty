import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./speech", () => ({ hear: vi.fn() }));

import { LocalTranscriber } from "./local_transcriber";
import { hear, type HearingEvent, type HearingSession } from "./speech";

let heardBy: (event: HearingEvent) => void;
let session: { push: ReturnType<typeof vi.fn>; stop: ReturnType<typeof vi.fn> };

beforeEach(() => {
  session = { push: vi.fn(), stop: vi.fn(async () => undefined) };
  vi.mocked(hear)
    .mockReset()
    .mockImplementation(async (onEvent) => {
      heardBy = onEvent;
      return session as unknown as HearingSession;
    });
});

const heard = (input: string, text: string, start: number, end: number): HearingEvent => ({
  kind: "heard",
  input,
  text,
  start,
  end,
  words: [],
});

describe("transcribing on this computer", () => {
  it("adds each thing heard to the transcript as it comes", async () => {
    const onChange = vi.fn();
    const onNotice = vi.fn();
    const live = new LocalTranscriber({ onChange, onNotice });
    await live.connect({ channels: ["mic", "system"] });
    heardBy(heard("mic", "Hello", 0, 1.2));
    heardBy(heard("system", "Hi there", 1.5, 2.25));
    heardBy(heard("mic", "   ", 3, 4));
    heardBy({ kind: "started", input: "mic" });
    heardBy({ kind: "failed", error: "Microphone lost" });
    expect(onChange).toHaveBeenCalledTimes(2);
    expect(onNotice).toHaveBeenCalledWith("Microphone lost");
    expect(
      live.transcript
        .turns()
        .map(({ speaker, startMs, endMs, text }) => ({ speaker, startMs, endMs, text })),
    ).toEqual([
      { speaker: "you", startMs: 0, endMs: 1200, text: "Hello" },
      { speaker: "system:?", startMs: 1500, endMs: 2250, text: "Hi there" },
    ]);
  });

  it("passes audio on only while connected", async () => {
    const live = new LocalTranscriber();
    live.pushBase64("mic", "AAAA");
    await live.connect({ channels: ["mic"] });
    live.pushBase64("mic", "");
    live.pushBase64("system", "BBBB");
    expect(session.push).toHaveBeenCalledTimes(1);
    expect(session.push).toHaveBeenCalledWith("system", "BBBB");
    await live.finish();
    live.pushBase64("mic", "CCCC");
    expect(session.stop).toHaveBeenCalledTimes(1);
    expect(session.push).toHaveBeenCalledTimes(1);
    await expect(live.connect({ channels: ["mic"] })).rejects.toThrow("Listening ended.");
  });

  it("stops a session that opens after it was closed", async () => {
    let open!: (value: HearingSession) => void;
    vi.mocked(hear).mockImplementation(
      () => new Promise<HearingSession>((resolve) => (open = resolve)),
    );
    const live = new LocalTranscriber();
    const connecting = live.connect({ channels: ["mic"] });
    live.close();
    open(session as unknown as HearingSession);
    await connecting;
    expect(session.stop).toHaveBeenCalledTimes(1);
    live.pushBase64("mic", "AAAA");
    expect(session.push).not.toHaveBeenCalled();
  });

  it("closes a running session", async () => {
    const live = new LocalTranscriber();
    await live.connect({ channels: ["mic"] });
    live.close();
    expect(session.stop).toHaveBeenCalledTimes(1);
  });
});
