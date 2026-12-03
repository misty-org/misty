import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const shortcuts = vi.hoisted(() => ({ handlers: new Map<string, () => void>() }));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, handler: () => void) => {
    shortcuts.handlers.set(id, handler);
  },
}));

import { useConversationSearch } from "./use_conversation_search";
import { requestChatFind } from "./chat_find";

const messages = [
  {
    id: "m1",
    role: "user",
    content: "the cat sat",
    createdAt: "",
    state: "completed",
    mode: "ask",
  },
  {
    id: "m2",
    role: "assistant",
    content: "cat and Cat and dog",
    createdAt: "",
    state: "completed",
    mode: "ask",
  },
] as never[];

function setup(id = "c1", list = messages) {
  const root = document.createElement("div");
  for (const message of list as { id: string; content: string }[]) {
    const element = document.createElement("div");
    element.dataset.messageId = message.id;
    element.textContent = message.content;
    element.scrollIntoView = vi.fn();
    root.append(element);
  }
  document.body.append(root);
  const ref = { current: root };
  return { root, ...renderHook(() => useConversationSearch(ref, list, id)) };
}

beforeEach(() => {
  if (!Range.prototype.getBoundingClientRect)
    Range.prototype.getBoundingClientRect = () =>
      ({ top: 0, bottom: 0, left: 0, right: 0, height: 0, width: 0 }) as DOMRect;
  if (!Range.prototype.getClientRects)
    Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
});
afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
});

describe("useConversationSearch", () => {
  it("finds nothing while closed and counts matches once open", () => {
    const { result } = setup();
    expect(result.current.total).toBe(0);
    act(() => shortcuts.handlers.get("chat.search")!());
    expect(result.current.open).toBe(true);
    act(() => result.current.setQuery("cat"));
    expect(result.current.total).toBe(3);
    expect(result.current.current).toBe(1);
  });

  it("steps forward and back around the matches", () => {
    const { result } = setup();
    act(() => shortcuts.handlers.get("chat.search")!());
    act(() => result.current.setQuery("cat"));
    act(() => result.current.next());
    expect(result.current.current).toBe(2);
    act(() => result.current.next());
    act(() => result.current.next());
    expect(result.current.current).toBe(1);
    act(() => result.current.previous());
    expect(result.current.current).toBe(3);
  });

  it("narrows by case and whole word, and reads patterns", () => {
    const { result } = setup();
    act(() => shortcuts.handlers.get("chat.search")!());
    act(() => result.current.setQuery("Cat"));
    act(() => result.current.setCaseSensitive(true));
    expect(result.current.total).toBe(1);
    act(() => result.current.setCaseSensitive(false));
    act(() => result.current.setQuery("ca"));
    act(() => result.current.setWholeWord(true));
    expect(result.current.total).toBe(0);
    act(() => result.current.setWholeWord(false));
    act(() => result.current.setUseRegex(true));
    act(() => result.current.setQuery("d.g"));
    expect(result.current.total).toBe(1);
    expect(result.current.useRegex).toBe(true);
  });

  it("closes on the shortcut again and with close()", () => {
    const { result } = setup();
    act(() => shortcuts.handlers.get("chat.search")!());
    act(() => shortcuts.handlers.get("chat.search")!());
    expect(result.current.open).toBe(false);
    act(() => shortcuts.handlers.get("chat.search")!());
    act(() => result.current.close());
    expect(result.current.open).toBe(false);
    expect(result.current.current).toBe(0);
  });

  it("opens on a find asked from elsewhere for this chat", () => {
    const { result } = setup("c9");
    act(() => requestChatFind("c9", " dog "));
    expect(result.current.open).toBe(true);
    expect(result.current.query).toBe("dog");
    expect(result.current.total).toBe(1);
  });

  it("ignores an empty find request", () => {
    const { result } = setup("c8");
    act(() => requestChatFind("c8", "   "));
    expect(result.current.open).toBe(false);
  });
});
