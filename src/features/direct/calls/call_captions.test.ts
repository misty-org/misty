import { afterEach, expect, it, vi } from "vitest";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", () => ui);
const voice = vi.hoisted(() => ({
  hear: vi.fn(),
  heard: undefined as undefined | ((event: { kind: string; text: string }) => void),
}));
vi.mock("@/features/voice", () => ({ hear: voice.hear }));
const hearing = vi.hoisted(() => ({ tapVoice: vi.fn() }));
vi.mock("./agent_hearing", () => hearing);

import { captionVoice } from "./call_captions";

const track = {} as MediaStreamTrack;
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  vi.clearAllMocks();
});

function session() {
  const open = { push: vi.fn(), stop: vi.fn(() => Promise.resolve()) };
  voice.hear.mockImplementation(async (onEvent) => {
    voice.heard = onEvent;
    return open;
  });
  return open;
}

it("says what was heard of your voice and stops hearing when done", async () => {
  const open = session();
  const untap = vi.fn();
  let pcm: ((chunk: Float32Array) => void) | undefined;
  hearing.tapVoice.mockImplementation(async (_track, onPcm) => {
    pcm = onPcm;
    return untap;
  });
  const say = vi.fn();
  const stop = captionVoice(track, say);
  await settle();
  const chunk = new Float32Array(4);
  pcm?.(chunk);
  expect(open.push).toHaveBeenCalledWith("caption", chunk);
  voice.heard?.({ kind: "heard", text: "hello there" });
  voice.heard?.({ kind: "heard", text: "   " });
  voice.heard?.({ kind: "partial", text: "hel" });
  expect(say).toHaveBeenCalledTimes(1);
  expect(say).toHaveBeenCalledWith("hello there");
  stop();
  expect(untap).toHaveBeenCalled();
  expect(open.stop).toHaveBeenCalled();
  voice.heard?.({ kind: "heard", text: "late" });
  expect(say).toHaveBeenCalledTimes(1);
});

it("lets go of the tap when stopped while it was opening", async () => {
  session();
  const untap = vi.fn();
  let tapped!: (stop: () => void) => void;
  hearing.tapVoice.mockReturnValue(new Promise((resolve) => (tapped = resolve)));
  const stop = captionVoice(track, vi.fn());
  await settle();
  stop();
  tapped(untap);
  await settle();
  expect(untap).toHaveBeenCalled();
});

it("stops the hearing session that opens after captions were stopped", async () => {
  const open = { push: vi.fn(), stop: vi.fn(() => Promise.resolve()) };
  let opened!: (value: typeof open) => void;
  voice.hear.mockReturnValue(new Promise((resolve) => (opened = resolve)));
  const stop = captionVoice(track, vi.fn());
  stop();
  opened(open);
  await settle();
  expect(open.stop).toHaveBeenCalled();
  expect(hearing.tapVoice).not.toHaveBeenCalled();
});

it("says so when captions can't start", async () => {
  voice.hear.mockRejectedValue(new Error("no model"));
  captionVoice(track, vi.fn());
  await settle();
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Captions of your voice couldn’t start.",
    tone: "error",
  });
});
