import { act, cleanup, render, waitFor } from "@testing-library/react";
import type { EmojiSection, EmojiSkinTones } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty/ui";

const picker = vi.hoisted(() => ({
  props: null as null | {
    sections: EmojiSection[];
    search(query: string): Array<{ emoji: string; name: string }>;
    skinTones?: EmojiSkinTones;
    onPick(emoji: string, keepOpen: boolean): void;
    open?: boolean;
  },
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  EmojiPicker: (props: NonNullable<typeof picker.props> & { children?: React.ReactNode }) => {
    picker.props = props;
    return <div data-testid="picker">{props.children}</div>;
  },
}));

import { ChatEmojiPicker, isJumbo } from "./ChatEmojiPicker";
import { emojiCategoryLabels, useFrequentEmoji, useSkinTone } from "./emoji_data";

const current = () => picker.props!;

beforeEach(() => {
  picker.props = null;
  useFrequentEmoji.getState().set([]);
  useSkinTone.getState().set(0);
});

afterEach(cleanup);

describe("the chat's emoji picker", () => {
  it("lists every category once the emoji have loaded", async () => {
    render(<ChatEmojiPicker onSelect={vi.fn()} />);
    expect(current().sections).toEqual([]);
    await waitFor(() => expect(current().sections.length).toBe(8));
    expect(current().sections.map((section) => section.title)).toEqual(
      Object.values(emojiCategoryLabels),
    );
    expect(current().sections[0]!.emojis.length).toBeGreaterThan(10);
  });

  it("puts the emoji used lately first, as they stood when the picker opened", async () => {
    useFrequentEmoji.getState().set(["👍", "not an emoji"]);
    const { rerender } = render(<ChatEmojiPicker open={false} onSelect={vi.fn()} />);
    await waitFor(() => expect(current().sections[0]?.title).toBe("Used lately"));
    expect(current().sections[0]!.emojis.map((choice) => choice.emoji)).toEqual(["👍"]);
    expect(current().sections[0]!.emojis[0]!.name).not.toContain("_");

    rerender(<ChatEmojiPicker open onSelect={vi.fn()} />);
    act(() => useFrequentEmoji.getState().set(["😄", "👍"]));
    expect(current().sections[0]!.emojis.map((choice) => choice.emoji)).toEqual(["👍"]);
  });

  it("remembers a picked emoji and hands it to the chat", async () => {
    const onSelect = vi.fn();
    render(<ChatEmojiPicker onSelect={onSelect} />);
    await waitFor(() => expect(current().sections.length).toBe(8));
    act(() => current().onPick("🎉", false));
    expect(onSelect).toHaveBeenCalledWith("🎉");
    expect(useFrequentEmoji.getState().value[0]).toBe("🎉");
  });

  it("finds emoji by name and draws them in the chosen skin tone", async () => {
    render(<ChatEmojiPicker onSelect={vi.fn()} />);
    expect(current().search("thumbs")).toEqual([]);
    await waitFor(() => expect(current().sections.length).toBe(8));
    const found = current().search("thumbs_up");
    expect(found[0]!.emoji).toBe("👍");
    expect(found.length).toBeLessThanOrEqual(120);

    expect(current().skinTones!.options).toHaveLength(6);
    expect(current().skinTones!.options[0]!.label).toBe("Default skin tone");
    act(() => current().skinTones!.onChange(3));
    expect(useSkinTone.getState().value).toBe(3);
    expect(current().skinTones!.value).toBe(3);
    const toned = current().search("thumbs_up")[0]!.emoji;
    expect(toned).toBe("👍🏽");
  });
});

describe("big emoji messages", () => {
  it("draws a message of only a few emoji large", () => {
    expect(isJumbo("🎉")).toBe(true);
    expect(isJumbo(" 👍🏽 ❤️ ")).toBe(true);
    expect(isJumbo("👨‍👩‍👧")).toBe(true);
  });

  it("keeps text, digits, empty and very long messages at their usual size", () => {
    expect(isJumbo("")).toBe(false);
    expect(isJumbo("nice 🎉")).toBe(false);
    expect(isJumbo("123")).toBe(false);
    expect(isJumbo("#")).toBe(false);
    expect(isJumbo("🎉".repeat(31))).toBe(false);
    expect(isJumbo("🎉".repeat(28))).toBe(false);
  });
});
