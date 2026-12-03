import { renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import {
  allNames,
  findEmoji,
  loadEmojiData,
  rememberEmoji,
  searchEmoji,
  useEmojiData,
  useFrequentEmoji,
  useSkinTone,
  withSkinTone,
  type ChatEmoji,
  type EmojiData,
} from "./emoji_data";

const thumbs: ChatEmoji = {
  names: ["thumbs_up", "+1"],
  surrogates: "👍",
  keywords: ["approve", "ok"],
  skins: [{ names: ["thumbs_up_light"], surrogates: "👍🏻" }],
};
const smile: ChatEmoji = { names: ["smile"], surrogates: "😄", keywords: ["happy"] };
const smiley: ChatEmoji = { names: ["smiley_cat"], surrogates: "😺" };
const upside: ChatEmoji = { names: ["upside_down_face"], surrogates: "🙃" };
const catsmile: ChatEmoji = { names: ["catsmile"], surrogates: "🐱" };

const data = {
  people: [smiley, smile, thumbs, upside, catsmile],
  nature: [],
  food: [],
  activity: [],
  travel: [],
  objects: [],
  symbols: [],
  flags: [],
} as EmojiData;

describe("finding emoji", () => {
  it("ranks an exact name, then a prefix, then a word, then inside, then a keyword", () => {
    expect(searchEmoji(data, ":smile:", []).map((e) => e.surrogates)).toEqual(["😄", "😺", "🐱"]);
    expect(searchEmoji(data, "down", []).map((e) => e.surrogates)).toEqual(["🙃"]);
    expect(searchEmoji(data, "happy", []).map((e) => e.surrogates)).toEqual(["😄"]);
    expect(searchEmoji(data, "  ", [])).toEqual([]);
  });

  it("puts recently used emoji first among equal matches", () => {
    const both = {
      ...data,
      people: [
        { names: ["sm_a"], surrogates: "A" },
        { names: ["sm_b"], surrogates: "B" },
      ],
    };
    expect(searchEmoji(both, "sm", ["B"]).map((e) => e.surrogates)).toEqual(["B", "A"]);
  });

  it("finds an emoji by itself or any of its skin tones", () => {
    expect(findEmoji(data, "👍🏻")).toBe(thumbs);
    expect(findEmoji(data, "😄")).toBe(smile);
    expect(findEmoji(data, "x")).toBeUndefined();
    expect(findEmoji(null, "😄")).toBeUndefined();
  });

  it("shows the chosen skin tone where the emoji has one", () => {
    expect(withSkinTone(thumbs, 1)).toBe("👍🏻");
    expect(withSkinTone(thumbs, 3)).toBe("👍");
    expect(withSkinTone(smile, 0)).toBe("😄");
    expect(allNames(thumbs)).toBe(":thumbs_up: :+1:");
  });
});

describe("remembering emoji", () => {
  it("keeps the most recent first, without repeats, up to its limit", () => {
    useFrequentEmoji.getState().set([]);
    rememberEmoji("👍");
    rememberEmoji("😄");
    rememberEmoji("👍");
    expect(useFrequentEmoji.getState().value).toEqual(["👍", "😄"]);
    for (let index = 0; index < 40; index += 1) rememberEmoji(String(index));
    expect(useFrequentEmoji.getState().value).toHaveLength(36);
  });

  it("only takes a skin tone it knows", () => {
    useSkinTone.getState().set(3);
    expect(useSkinTone.getState().value).toBe(3);
  });
});

describe("loading the set", () => {
  it("loads the bundled emoji once and hands them to the hook", async () => {
    const first = loadEmojiData();
    expect(loadEmojiData()).toBe(first);
    const loaded = await first;
    expect(loaded.people.length).toBeGreaterThan(0);
    const { result } = renderHook(() => useEmojiData());
    await waitFor(() => expect(result.current).not.toBeNull());
  });
});
