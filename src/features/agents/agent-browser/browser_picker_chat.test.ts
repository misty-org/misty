import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { formatPickedElementPrompt, useBrowserPicker } from "./use_browser_picker";
import {
  sendPickedElementToChat,
  useBrowserElementToChatListener,
} from "./browser_chat_bridge";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  tab: { byPerson: true, busy: false, viewId: "page-1" },
}));

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({ agentTab: () => mocks.tab }));
vi.mock("@/shared/shortcuts/browser_commands", () => ({ visibleBrowserSurface: () => true }));

beforeEach(() => {
  vi.clearAllMocks();
});

describe("useBrowserPicker sendToChat", () => {
  it("formats element prompt cleanly", () => {
    expect(
      formatPickedElementPrompt({
        selector: "body > :nth-child(2)",
        url: "https://example.com/app",
        mode: "annotate",
        note: "Fix spacing here",
      }),
    ).toBe("Fix spacing here\nPage: https://example.com/app\nSelector: body > :nth-child(2)");
  });

  it("verifies the live element before sending to chat and rejects stale changes", async () => {
    const el = document.createElement("section");
    el.dataset.browserShortcuts = "page-1";
    const onSendToChat = vi.fn();

    mocks.invoke
      .mockResolvedValueOnce("body > :nth-child(2)")
      .mockResolvedValueOnce("body > :nth-child(2)")
      .mockResolvedValueOnce(null);

    const { result } = renderHook(() =>
      useBrowserPicker({
        owner: "me",
        page: "page-1",
        scopeId: "person-1",
        url: "https://example.com",
        enabled: true,
        section: { current: el },
        onSendToChat,
      }),
    );

    act(() => result.current.start?.("annotate"));
    await waitFor(() => expect(result.current.sendToChat).toBeDefined());

    await act(async () => {
      await result.current.sendToChat?.("Align button");
    });

    expect(onSendToChat).toHaveBeenCalledWith({
      selector: "body > :nth-child(2)",
      url: "https://example.com",
      mode: "annotate",
      note: "Align button",
    });

    onSendToChat.mockClear();
    mocks.invoke
      .mockResolvedValueOnce("body > :nth-child(3)")
      .mockResolvedValueOnce("body > :nth-child(9)");

    act(() => result.current.start?.("copy"));
    await waitFor(() => expect(result.current.sendToChat).toBeDefined());

    await act(async () => {
      await result.current.sendToChat?.("Stale");
    });
    expect(onSendToChat).not.toHaveBeenCalled();
  });

  it("bridges picked elements into the matching conversation composer draft", () => {
    let draft = "Existing note";
    const setDraft = vi.fn((update: string | ((prev: string) => string)) => {
      draft = typeof update === "function" ? update(draft) : update;
    });
    const focus = vi.fn();
    const textareaRef = { current: { focus } as unknown as HTMLTextAreaElement };

    renderHook(() => useBrowserElementToChatListener("conv-1", setDraft, textareaRef));

    act(() => {
      sendPickedElementToChat("conv-other", {
        selector: "body > :nth-child(1)",
        url: "https://example.com",
        mode: "copy",
      });
    });
    expect(setDraft).not.toHaveBeenCalled();

    act(() => {
      sendPickedElementToChat("conv-1", {
        selector: "body > :nth-child(4)",
        url: "https://example.com/settings",
        mode: "annotate",
        note: "Make header sticky",
      });
    });
    expect(draft).toBe(
      "Existing note\n\nMake header sticky\nPage: https://example.com/settings\nSelector: body > :nth-child(4)",
    );
    expect(focus).toHaveBeenCalledOnce();
  });
});
