import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  BROWSER_ELEMENT_TO_CHAT_EVENT,
  useBrowserElementToChatListener,
  type BrowserElementToChatDetail,
} from "./browser_chat_bridge";

describe("useBrowserElementToChatListener", () => {
  it("bridges picked elements into the matching conversation composer draft", () => {
    let draft = "Existing note";
    const setDraft = vi.fn((update: string | ((prev: string) => string)) => {
      draft = typeof update === "function" ? update(draft) : update;
    });
    const focus = vi.fn();
    const textareaRef = { current: { focus } as unknown as HTMLTextAreaElement };

    renderHook(() => useBrowserElementToChatListener("conv-1", setDraft, textareaRef));

    act(() => {
      window.dispatchEvent(
        new CustomEvent<BrowserElementToChatDetail>(BROWSER_ELEMENT_TO_CHAT_EVENT, {
          detail: { conversationId: "conv-other", prompt: "Ignored" },
        }),
      );
    });
    expect(setDraft).not.toHaveBeenCalled();

    act(() => {
      window.dispatchEvent(
        new CustomEvent<BrowserElementToChatDetail>(BROWSER_ELEMENT_TO_CHAT_EVENT, {
          detail: {
            conversationId: "conv-1",
            prompt:
              "Make header sticky\nPage: https://example.com/settings\nSelector: body > :nth-child(4)",
          },
        }),
      );
    });
    expect(draft).toBe(
      "Existing note\n\nMake header sticky\nPage: https://example.com/settings\nSelector: body > :nth-child(4)",
    );
    expect(focus).toHaveBeenCalledOnce();
  });
});
