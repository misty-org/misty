import { describe, expect, it, vi } from "vitest";
import { SpokenSentences, shownElements, spokenParts, spokenText } from "./companion_sentences";

const sketch = (lines: string[], closed = true) =>
  ["```misty-sketch", JSON.stringify({ surface: "board" }), ...lines, closed ? "```" : ""].join(
    "\n",
  );

describe("what the agent on the cursor says aloud", () => {
  it("leaves out code, its own tags and a tag still being written", () => {
    expect(spokenText("Open settings [OPEN:settings]. ```js\nx()\n``` Then save [TASK:")).toBe(
      "Open settings . Then save",
    );
  });

  it("notes where in the speech it points, so the pointer moves as it's said", () => {
    const parts = spokenParts("Click here [POINT:120,40:Save] and wait [POINT:none] then go.");
    expect(parts.points).toEqual([{ tag: "[POINT:120,40:Save]", at: 9 }]);
    expect(parts.text).toBe("Click here and wait then go.");
    expect(parts.narrated).toBe(false);
  });

  it("narrates a drawing, each part shown as its words are said", () => {
    const answer = `Let me sketch it. ${sketch([
      JSON.stringify({
        id: "a",
        type: "rectangle",
        x: 0,
        y: 0,
        width: 10,
        height: 10,
        say: "First the server",
      }),
      JSON.stringify({ id: "b", type: "arrow", from: "a", to: "c" }),
      JSON.stringify({
        id: "c",
        type: "ellipse",
        x: 20,
        y: 0,
        width: 10,
        height: 10,
        say: "then the database!",
      }),
    ])} That's it.`;
    const parts = spokenParts(answer);
    expect(parts.narrated).toBe(true);
    expect(parts.text).toBe("Let me sketch it. First the server. then the database! That's it.");
    expect(parts.marks.map((mark) => mark.id)).toEqual(["a", "b", "c"]);
    expect(parts.marks[1]!.at).toBe(parts.marks[0]!.at);

    const said: string[] = [];
    const sentences = new SpokenSentences((sentence) => said.push(sentence));
    for (let end = 1; end <= parts.text.length; end += 1)
      sentences.update(parts.text.slice(0, end));
    sentences.finish(parts.text);
    expect(said).toEqual([
      "Let me sketch it.",
      "First the server.",
      "then the database!",
      "That's it.",
    ]);
    expect([...shownElements(parts, sentences, 2)!]).toEqual(["a", "b"]);
    expect([...shownElements(parts, sentences, 4)!]).toEqual(["a", "b", "c"]);
    expect(shownElements(spokenParts("No drawing."), sentences, 1)).toBeUndefined();
  });

  it("speaks only what was said before a drawing still being written", () => {
    const parts = spokenParts(
      `Here goes. ${sketch([JSON.stringify({ id: "a", type: "rectangle", say: "Box" })], false)}`,
    );
    expect(parts.text.trim()).toBe("Here goes.");
  });

  it("hands each finished sentence on once, keeping the rest until it ends", () => {
    const onSentence = vi.fn();
    const sentences = new SpokenSentences(onSentence);
    sentences.update("Hello there. How");
    sentences.update("Hello there. How are you? Fine");
    sentences.finish("Hello there. How are you? Fine   ");
    expect(onSentence.mock.calls.map(([sentence]) => sentence)).toEqual([
      "Hello there.",
      "How are you?",
      "Fine",
    ]);
    expect(sentences.items).toHaveLength(3);
    expect(sentences.itemAt(0)).toBe(0);
    expect(sentences.itemAt(14)).toBe(1);
    expect(sentences.itemAt(500)).toBeUndefined();
  });
});
