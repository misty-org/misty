import { act, cleanup, fireEvent, render, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import {
  TestingClearChatScrollPositions,
  useChatScrollRestoration,
} from "./use_chat_scroll_restoration";
import { useMessageEditing } from "./use_message_editing";

type Props = {
  conversationId?: string;
  ids: string[];
  scrollHeight?: number;
  target?: string;
  onReachTop?: () => void;
  tops?: Record<string, number>;
};

function Chat(props: Props) {
  const scroll = useChatScrollRestoration({
    viewerId: "me",
    spaceId: "s",
    conversationId: props.conversationId ?? "c",
    ready: true,
    messages: props.ids.map((id) => ({ id })),
    targetMessageId: props.target,
    onReachTop: props.onReachTop,
  });
  return (
    <div
      data-testid="scroller"
      ref={(element) => {
        scroll.scrollRef.current = element;
        if (!element) return;
        Object.defineProperty(element, "clientHeight", { configurable: true, value: 200 });
        Object.defineProperty(element, "scrollHeight", {
          configurable: true,
          value: props.scrollHeight ?? 2_000,
        });
        element.getBoundingClientRect = () => ({ top: 0 }) as DOMRect;
      }}
      onScroll={scroll.onScroll}
    >
      {props.ids.map((id) => (
        <div
          key={id}
          id={`message-${id}`}
          ref={(element) => {
            if (!element) return;
            element.getBoundingClientRect = () =>
              ({ top: (props.tops?.[id] ?? 0) - scroller().scrollTop }) as DOMRect;
            element.scrollIntoView = vi.fn();
          }}
        />
      ))}
    </div>
  );
}

const scroller = () => document.querySelector<HTMLElement>("[data-testid=scroller]")!;

beforeEach(() => {
  window.sessionStorage.clear();
  TestingClearChatScrollPositions();
});

afterEach(cleanup);

describe("where a chat opens", () => {
  it("opens where the person left it in this session", () => {
    window.sessionStorage.setItem(
      "misty.chat-scroll.v1:me:s:c",
      JSON.stringify({ scrollTop: 700, atBottom: false }),
    );
    render(<Chat ids={["a"]} />);
    expect(scroller().scrollTop).toBe(700);
  });

  it("opens at the bottom when what was kept is unreadable", () => {
    window.sessionStorage.setItem(
      "misty.chat-scroll.v1:me:s:c",
      JSON.stringify({ scrollTop: "x" }),
    );
    render(<Chat ids={["a"]} />);
    expect(scroller().scrollTop).toBe(1_800);
    cleanup();
    TestingClearChatScrollPositions();
    window.sessionStorage.setItem("misty.chat-scroll.v1:me:s:c", "{");
    render(<Chat ids={["a"]} />);
    expect(scroller().scrollTop).toBe(1_800);
  });

  it("brings a linked message into view instead", () => {
    render(<Chat ids={["a", "b"]} target="b" />);
    const target = document.getElementById("message-b")!;
    expect(target.scrollIntoView).toHaveBeenCalledWith({ block: "center" });
  });
});

describe("near the top", () => {
  it("asks for older messages when scrolled near the top or when everything fits", () => {
    const onReachTop = vi.fn();
    const { rerender } = render(<Chat ids={["a"]} onReachTop={onReachTop} />);
    expect(onReachTop).not.toHaveBeenCalled();
    scroller().scrollTop = 100;
    fireEvent.scroll(scroller());
    expect(onReachTop).toHaveBeenCalledTimes(1);
    rerender(<Chat ids={["a", "b"]} onReachTop={onReachTop} scrollHeight={150} />);
    expect(onReachTop).toHaveBeenCalledTimes(2);
  });

  it("keeps the message being read in place when older ones load above it", () => {
    const { rerender } = render(<Chat ids={["a"]} tops={{ a: 0 }} />);
    scroller().scrollTop = 900;
    fireEvent.scroll(scroller());
    rerender(<Chat ids={["z", "a"]} tops={{ z: 0, a: 400 }} />);
    expect(scroller().scrollTop).toBe(1_300);
  });
});

describe("editing a message", () => {
  it("fills the editor with the message's text and hands focus back when done", () => {
    vi.useFakeTimers();
    const holder = document.createElement("div");
    holder.id = "message-m1";
    const actions = document.createElement("button");
    actions.setAttribute("aria-label", "Message actions");
    holder.append(actions);
    document.body.append(holder);
    const { result } = renderHook(() => useMessageEditing());
    act(() =>
      result.current.begin({
        id: "m1",
        content: [{ type: "text", text: "hello" }],
      } as SpaceMessage),
    );
    expect(result.current.editingMessageId).toBe("m1");
    expect(result.current.editingText).toBe("hello");
    act(() => result.current.cancel("m1"));
    expect(result.current.editingMessageId).toBe("");
    act(() => vi.runAllTimers());
    expect(document.activeElement).toBe(actions);
    holder.remove();
    vi.useRealTimers();
  });
});
