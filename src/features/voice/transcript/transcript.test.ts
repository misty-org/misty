import { describe, expect, it } from "vitest";
import { speakerKey, type Segment } from "./segment";
import { Transcript } from "./transcript";

function segment(id: string, more: Partial<Segment> = {}): Segment {
  return {
    id,
    sessionId: "s",
    sequence: 0,
    revision: 1,
    startMs: 0,
    endMs: 1000,
    sourceLanguage: "en",
    targetLanguage: "en",
    sourceText: "words",
    translatedText: "",
    final: true,
    state: "complete",
    channel: "mic",
    ...more,
  };
}

describe("speaker keys", () => {
  it("names the microphone as you and other audio by channel and speaker", () => {
    expect(speakerKey({ channel: "mic" })).toBe("you");
    expect(speakerKey({ channel: "mic", speaker: "2" })).toBe("you:2");
    expect(speakerKey({ channel: "system", speaker: "1" })).toBe("system:1");
    expect(speakerKey({})).toBe("audio:?");
  });
});

describe("a transcript", () => {
  it("keeps newer revisions and never changes a final segment", () => {
    const transcript = new Transcript();
    expect(transcript.accept(segment("a", { final: false, sourceText: "hel" }))).toBe(true);
    expect(transcript.accept(segment("a", { final: false, sourceText: "old" }))).toBe(false);
    expect(transcript.accept(segment("a", { revision: 2, sourceText: "hello" }))).toBe(true);
    expect(transcript.accept(segment("a", { revision: 3, sourceText: "changed" }))).toBe(false);
    expect(transcript.accept(segment("b", { sourceText: "  " }))).toBe(false);
    expect(transcript.latest(5).map((entry) => entry.sourceText)).toEqual(["hello"]);
  });

  it("joins one speaker's segments into turns in the order they were said", () => {
    const transcript = new Transcript();
    transcript.accept(
      segment("c", {
        startMs: 3000,
        endMs: 4000,
        channel: "system",
        speaker: "1",
        sourceText: "Hi.",
      }),
    );
    transcript.accept(
      segment("b", { startMs: 1000, endMs: 2500, sourceText: " there ", final: false }),
    );
    transcript.accept(segment("a", { startMs: 0, endMs: 900, sourceText: "Hello" }));
    transcript.accept(
      segment("d", {
        startMs: 3000,
        sequence: 1,
        channel: "system",
        speaker: "1",
        sourceText: "Bye.",
      }),
    );
    expect(transcript.turns()).toEqual([
      {
        speaker: "you",
        channel: "mic",
        startMs: 0,
        endMs: 2500,
        text: "Hello there",
        final: false,
        segmentIds: ["a", "b"],
      },
      {
        speaker: "system:1",
        channel: "system",
        startMs: 3000,
        endMs: 4000,
        text: "Hi. Bye.",
        final: true,
        segmentIds: ["c", "d"],
      },
    ]);
    expect(transcript.text()).toBe("you: Hello there\nsystem:1: Hi. Bye.");
    expect(transcript.text((speaker) => (speaker === "you" ? "Me" : "Them"))).toBe(
      "Me: Hello there\nThem: Hi. Bye.",
    );
    transcript.clear();
    expect(transcript.turns()).toEqual([]);
  });
});
