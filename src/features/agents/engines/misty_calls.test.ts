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
  extractOnEngine,
  followUpOnEngine,
  objectIn,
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
