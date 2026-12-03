import { beforeEach, describe, expect, it, vi } from "vitest";

const engine = vi.hoisted(() => ({
  reply: { text: "", error: "" as string | undefined },
  runs: [] as Array<{ prompt: string; key: string; images?: unknown[] }>,
}));
vi.mock("./engine_run", () => ({
  runOnEngine: vi.fn(async (request: { prompt: string; key: string; images?: unknown[] }) => {
    engine.runs.push(request);
    if (engine.reply instanceof Error) throw engine.reply;
    return engine.reply;
  }),
}));

import {
  cleanupOnEngine,
  extractOnEngine,
  followUpOnEngine,
  objectIn,
  refinePointOnEngine,
  screenModelOnEngine,
} from "./misty_calls";

const answer = (text: string, error?: string) => {
  engine.reply = { text, error };
};

beforeEach(() => {
  engine.runs.length = 0;
  answer("");
});

describe("Misty's one-off jobs on the default engine", () => {
  it("finds the JSON object in a reply, fenced or not", () => {
    expect(objectIn('Here:\n```json\n{"a":1}\n```')).toEqual({ a: 1 });
    expect(objectIn('prefix {"b":[1,2]} suffix')).toEqual({ b: [1, 2] });
    expect(objectIn("[1,2]")).toBeUndefined();
    expect(objectIn("no json")).toBeUndefined();
  });

  it("reads where an element is in a picture, and only inside it", async () => {
    const image = {
      mimeType: "image/png",
      dataUrl: "data:image/png;base64,A",
      width: 200,
      height: 100,
    };
    answer("It's at [POINT: 40, 60]");
    await expect(
      refinePointOnEngine({ image, label: "Save", hint: { x: 10.7, y: 20 } }),
    ).resolves.toEqual({ found: true, x: 40, y: 60 });
    expect(engine.runs[0]!.prompt).toContain("near (10, 20)");
    expect(engine.runs[0]!.images).toEqual([image]);
    answer("[POINT:none]");
    expect((await refinePointOnEngine({ image, label: "x", hint: { x: 0, y: 0 } })).found).toBe(
      false,
    );
    answer("[POINT:500,10]");
    expect((await refinePointOnEngine({ image, label: "x", hint: { x: 0, y: 0 } })).found).toBe(
      false,
    );
  });

  it("fails a job whose engine run failed with nothing said", async () => {
    answer("", "Engine not signed in");
    await expect(
      extractOnEngine({ instruction: "x", schema: {}, url: "u", title: "t", markdown: "" }),
    ).rejects.toThrow("Engine not signed in");
  });

  it("turns a page into data, or says it couldn't", async () => {
    answer('```json\n{"price": 12}\n```');
    await expect(
      extractOnEngine({
        instruction: "price",
        schema: { type: "object" },
        url: "https://shop",
        title: 'A "b"',
        markdown: "Price 12",
      }),
    ).resolves.toEqual({ data: { price: 12 } });
    expect(engine.runs[0]!.prompt).toContain(`title="A 'b'"`);
    answer("I can't");
    await expect(
      extractOnEngine({ instruction: "price", schema: {}, url: "u", title: "t", markdown: "" }),
    ).rejects.toThrow("couldn't be read into data");
  });

  it("routes a message sent mid-task, steering when unsure", async () => {
    answer('{"route":"queue"}');
    expect(await followUpOnEngine({ conversation: [], new_message: "also do X" })).toEqual({
      route: "queue",
    });
    answer('{"route":"stop"}');
    expect((await followUpOnEngine({ conversation: [], new_message: "stop" })).route).toBe("stop");
    answer("not sure");
    expect((await followUpOnEngine({ conversation: [], new_message: "hmm" })).route).toBe("steer");
    answer("", "failed");
    expect((await followUpOnEngine({ conversation: [], new_message: "hmm" })).route).toBe("steer");
  });

  it("tidies dictation, keeping the words as spoken when the engine can't", async () => {
    answer("<dictation>Hello, Ada.</dictation>");
    await expect(
      cleanupOnEngine({
        text: " um hello ada ",
        style: "weird",
        dictionary: [" Ada ", ""],
        language: "en",
      }),
    ).resolves.toEqual({ text: "Hello, Ada." });
    expect(engine.runs[0]!.prompt).toContain("Style: plain");
    expect(engine.runs[0]!.prompt).toContain("Dictionary: Ada");
    answer("", "offline");
    await expect(
      cleanupOnEngine({ text: "keep me", style: "formal", dictionary: [], language: "" }),
    ).resolves.toEqual({ text: "keep me" });
    await expect(
      cleanupOnEngine({ text: "  ", style: "plain", dictionary: [], language: "" }),
    ).resolves.toEqual({ text: "" });
    expect(engine.runs).toHaveLength(2);
  });

  it("answers a screen model's chat with the screenshots attached", async () => {
    answer("click 3");
    const result = await screenModelOnEngine([
      { role: "system", content: "Be brief" },
      {
        role: "user",
        content: [
          { type: "text", text: "What next?" },
          { type: "image_url", image_url: { url: "data:image/png;base64,AAA" } },
          { type: "image_url", image_url: { url: "https://not-inline.example/x.png" } },
        ],
      },
      { role: "assistant", content: "earlier" },
    ]);
    expect(result.choices[0]!.message.content).toBe("click 3");
    const run = engine.runs[0]!;
    expect(run.images).toEqual([{ mimeType: "image/png", dataUrl: "data:image/png;base64,AAA" }]);
    expect(run.prompt).toContain("## Instructions\n\nBe brief");
    expect(run.prompt).toContain("[screenshot 1, attached]");
    expect(run.prompt).toContain("## Your earlier reply");
  });
});
