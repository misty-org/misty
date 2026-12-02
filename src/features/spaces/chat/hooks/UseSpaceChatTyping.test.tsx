import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMember } from "@/features/spaces/api/dto/entities";
import { spaceTypingScopeKey } from "@/features/spaces/list/realtime_types";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceChatTyping } from "./use_space_chat_typing";

const members = [
  { user_id: "me", name: "Me" },
  { user_id: "ana", name: "Ana" },
  { user_id: "bo", name: "Bo" },
  { user_id: "cy", name: "Cy" },
] as SpaceMember[];

const sendTyping = vi.fn();

beforeEach(() => {
  vi.useFakeTimers();
  sendTyping.mockReset();
  useSpacesStore.setState({ sendTyping, typingByConversation: {} } as never);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function typing(byUser: Record<string, number>) {
  act(() => {
    useSpacesStore.setState({
      typingByConversation: { [spaceTypingScopeKey("s", "c")]: byUser },
    } as never);
  });
}

describe("saying the person is typing", () => {
  it("tells others once, refreshes after a second and stops after a pause", () => {
    const { result } = renderHook(() =>
      useSpaceChatTyping({ spaceId: "s", conversationId: "c", currentUserId: "me", members }),
    );
    act(() => result.current.onTextInput("h"));
    act(() => result.current.onTextInput("he"));
    expect(sendTyping).toHaveBeenCalledTimes(1);
    expect(sendTyping).toHaveBeenLastCalledWith("s", "c", true);
    act(() => vi.advanceTimersByTime(1_100));
    act(() => result.current.onTextInput("hel"));
    expect(sendTyping).toHaveBeenCalledTimes(2);
    act(() => vi.advanceTimersByTime(1_900));
    expect(sendTyping).toHaveBeenLastCalledWith("s", "c", false);
  });

  it("stops at once when the text is cleared, and on leaving", () => {
    const { result, unmount } = renderHook(() =>
      useSpaceChatTyping({ spaceId: "s", conversationId: "c", currentUserId: "me", members }),
    );
    act(() => result.current.onTextInput("   "));
    expect(sendTyping).not.toHaveBeenCalled();
    act(() => result.current.onTextInput("hi"));
    act(() => result.current.onTextInput(""));
    expect(sendTyping).toHaveBeenLastCalledWith("s", "c", false);
    act(() => result.current.onTextInput("again"));
    unmount();
    expect(sendTyping).toHaveBeenLastCalledWith("s", "c", false);
  });
});

describe("who else is typing", () => {
  it("names others but never the person, and lets them expire", () => {
    const { result } = renderHook(() =>
      useSpaceChatTyping({ spaceId: "s", conversationId: "c", currentUserId: "me", members }),
    );
    expect(result.current.label).toBe("");
    typing({ me: Date.now() + 1_000, ana: Date.now() + 1_000, ghost: Date.now() + 1_000 });
    expect(result.current.label).toBe("Ana is typing…");
    expect(result.current.names).toEqual([{ userId: "ana", name: "Ana" }]);
    act(() => vi.advanceTimersByTime(1_100));
    expect(result.current.label).toBe("");
  });

  it("puts agents first and counts the rest", () => {
    const { result, rerender } = renderHook(
      (agents: string[]) =>
        useSpaceChatTyping({
          spaceId: "s",
          conversationId: "c",
          currentUserId: "me",
          members,
          agents,
        }),
      { initialProps: ["Scout"] },
    );
    typing({ ana: Date.now() + 5_000 });
    expect(result.current.label).toBe("Scout and Ana are typing…");
    typing({ ana: Date.now() + 5_000, bo: Date.now() + 5_000, cy: Date.now() + 5_000 });
    expect(result.current.label).toBe("Scout, Ana and 2 others are typing…");
    rerender([]);
    expect(result.current.label).toBe("Ana, Bo and 1 others are typing…");
  });
});
