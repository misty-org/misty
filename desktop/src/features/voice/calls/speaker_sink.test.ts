import { afterEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => new Promise(() => undefined)) }));

import { useSavedSpeaker } from "@/shared/lib/audio_devices";
import { speakerSink } from "./speaker_sink";

const proto = HTMLMediaElement.prototype as unknown as Record<string, unknown>;

afterEach(() => {
  delete proto.setSinkId;
  useSavedSpeaker.setState({ value: "" });
  vi.restoreAllMocks();
});

it("routes a context that picks its own speaker, following the saved choice", () => {
  useSavedSpeaker.setState({ value: "spk-1" });
  const context = {
    state: "suspended",
    destination: { name: "dest" },
    resume: vi.fn(() => Promise.resolve()),
    setSinkId: vi.fn(() => Promise.resolve()),
  } as unknown as AudioContext;
  const sink = speakerSink(context);
  expect(sink.destination).toBe(context.destination);
  expect(context.resume).toHaveBeenCalled();
  expect(
    (context as unknown as { setSinkId: ReturnType<typeof vi.fn> }).setSinkId,
  ).toHaveBeenCalledWith("spk-1");
  useSavedSpeaker.setState({ value: "spk-2" });
  useSavedSpeaker.setState({ value: "spk-2" });
  const setSinkId = (context as unknown as { setSinkId: ReturnType<typeof vi.fn> }).setSinkId;
  expect(setSinkId.mock.calls.map((call) => call[0])).toEqual(["spk-1", "spk-2"]);
  sink.close();
  useSavedSpeaker.setState({ value: "spk-3" });
  expect(setSinkId).toHaveBeenCalledTimes(2);
});

it("plays through an audio element where only elements pick a speaker", () => {
  const elementSink = vi.fn(() => Promise.resolve());
  proto.setSinkId = elementSink;
  const play = vi
    .spyOn(HTMLMediaElement.prototype, "play")
    .mockImplementation(() => Promise.resolve());
  const pause = vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => undefined);
  const stream = { stream: {} };
  const context = {
    state: "running",
    destination: {},
    resume: vi.fn(),
    createMediaStreamDestination: vi.fn(() => stream),
  } as unknown as AudioContext;
  useSavedSpeaker.setState({ value: "spk-9" });
  const sink = speakerSink(context);
  expect(sink.destination).toBe(stream);
  expect(elementSink).toHaveBeenCalledWith("spk-9");
  expect(play).toHaveBeenCalled();
  expect(context.resume).not.toHaveBeenCalled();
  sink.close();
  expect(pause).toHaveBeenCalled();
});
