import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({ threads: vi.fn(), personAvatar: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/spaces/chat/emoji/ChatEmojiPicker", () => ({
  ChatEmojiPicker: (props: { children: unknown; onSelect(emoji: string): void }) => (
    <>
      {props.children as never}
      <button type="button" onClick={() => props.onSelect("🎉")}>
        Pick party
      </button>
    </>
  ),
  isJumbo: () => false,
}));

import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { ChatThreadColumn, ChatThreadHeader } from "./ChatThreadColumn";

let ids = 0;

function message(id: string, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq: 1,
    space_id: "sp",
    conversation_id: "c",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: `text of ${id}` }],
    artifacts: [],
    reactions: [],
    created_at: "2026-11-30T10:00:00Z",
    ...extra,
  } as SpaceMessage;
}

function column(overrides: Partial<Parameters<typeof ChatThreadColumn>[0]> = {}) {
  ids += 1;
  const props = {
    spaceId: "sp",
    threadId: `t${ids}`,
    root: message("root"),
    replies: [
      message("r1", { created_at: "2026-11-30T10:01:00Z" }),
      message("r2", {
        created_at: "2026-11-30T10:02:00Z",
        sender_user_id: "bo",
        sender_name: "Bo",
      }),
    ],
    loading: false,
    loadingOlder: false,
    hasOlder: false,
    error: "",
    canWrite: true,
    typingLabel: "",
    channelName: "#general",
    onTypingInput: vi.fn(),
    onStopTyping: vi.fn(),
    onLoadOlder: vi.fn(async () => true),
    onSend: vi.fn(async () => undefined),
    onRetry: vi.fn(),
    ...overrides,
  };
  render(<ChatThreadColumn {...props} />);
  return props;
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.personAvatar.mockRejectedValue(new Error("none"));
  useChatSidePanel.getState().reset();
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("a thread beside the chat", () => {
  it("shows the root, the reply count and the replies", () => {
    column();
    expect(screen.getByText("text of root")).toBeTruthy();
    expect(screen.getByText("2 replies")).toBeTruthy();
    expect(screen.getByText("text of r1")).toBeTruthy();
    expect(screen.getByText("Bo")).toBeTruthy();
  });

  it("uses the root's own reply count and says one reply", () => {
    column({ root: message("root", { reply_count: 1 }), replies: [] });
    expect(screen.getByText("1 reply")).toBeTruthy();
  });

  it("says when the root message is gone and offers no composer", () => {
    column({ root: undefined });
    expect(screen.getByText("This message is no longer here.")).toBeTruthy();
    expect(screen.queryByRole("textbox", { name: "Reply" })).toBeNull();
  });

  it("offers no composer to someone who can only read", () => {
    column({ canWrite: false });
    expect(screen.queryByRole("textbox", { name: "Reply" })).toBeNull();
  });

  it("sends a reply on Enter, clears the box and stops typing", () => {
    const props = column();
    const box = screen.getByRole("textbox", { name: "Reply" });
    fireEvent.change(box, { target: { value: "on it" } });
    expect(props.onTypingInput).toHaveBeenCalledWith("on it");
    fireEvent.keyDown(box, { key: "Enter" });
    expect(props.onSend).toHaveBeenCalledWith("on it");
    expect(props.onStopTyping).toHaveBeenCalled();
    expect((box as HTMLTextAreaElement).value).toBe("");
  });

  it("keeps a new line on Shift+Enter and sends nothing blank", () => {
    const props = column();
    const box = screen.getByRole("textbox", { name: "Reply" });
    fireEvent.change(box, { target: { value: "   " } });
    fireEvent.keyDown(box, { key: "Enter", shiftKey: true });
    fireEvent.submit(box.closest("form")!);
    expect(props.onSend).not.toHaveBeenCalled();
    expect((screen.getByRole("button", { name: "Send reply" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it("adds a picked emoji to the reply", () => {
    column();
    fireEvent.change(screen.getByRole("textbox", { name: "Reply" }), { target: { value: "yay " } });
    fireEvent.click(screen.getByRole("button", { name: "Pick party" }));
    expect((screen.getByRole("textbox", { name: "Reply" }) as HTMLTextAreaElement).value).toBe(
      "yay 🎉",
    );
  });

  it("marks a reply that wasn't sent and retries it", () => {
    const failed = message("r3", { local_delivery_state: "failed", sender_user_id: "me" });
    const props = column({ replies: [failed] });
    expect(screen.getByText("Not sent")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(props.onRetry).toHaveBeenCalledWith(failed);
  });

  it("keeps a grouped reply's failure and retry visible without hover", () => {
    const first = message("r1", { sender_user_id: "me" });
    const failed = message("r2", { sender_user_id: "me", local_delivery_state: "failed" });
    const props = column({ replies: [first, failed] });
    const retry = screen.getByRole("button", { name: "Retry" });
    expect(retry.closest('[role="status"]')?.textContent).toContain("Not sent");
    expect(retry.closest('[role="toolbar"]')).toBeNull();
    fireEvent.click(retry);
    expect(props.onRetry).toHaveBeenCalledWith(failed);
  });

  it("shows an error once loading has stopped", () => {
    column({ error: "Replies couldn't load." });
    expect(screen.getByText("Replies couldn't load.")).toBeTruthy();
  });

  it("loads older replies when scrolled to the top, once at a time", async () => {
    let finish!: (value: boolean) => void;
    const onLoadOlder = vi.fn(
      () =>
        new Promise<boolean>((resolve) => {
          finish = resolve;
        }),
    );
    // A zero-height jsdom viewport fills itself at mount. Use a scrollable
    // thread and reader-driven scrolls so the test exercises actual pagination.
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
    vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(1600);
    column({ hasOlder: true, onLoadOlder });
    const list = screen.getByRole("region", { name: "Thread" }).firstElementChild!;
    expect(onLoadOlder).not.toHaveBeenCalled();
    fireEvent.wheel(list, { deltaY: -300 });
    list.scrollTop = 300;
    fireEvent.scroll(list);
    list.scrollTop = 100;
    fireEvent.scroll(list);
    expect(onLoadOlder).toHaveBeenCalledTimes(1);
    await act(async () => finish(true));
    list.scrollTop = 0;
    fireEvent.scroll(list);
    expect(onLoadOlder).toHaveBeenCalledTimes(2);
  });

  it("doesn't page while there is nothing older", () => {
    const props = column();
    fireEvent.scroll(screen.getByRole("region", { name: "Thread" }).firstElementChild!);
    expect(props.onLoadOlder).not.toHaveBeenCalled();
  });

  it("shows an agent's reply under the agent's name", () => {
    column({
      replies: [
        message("r9", {
          sender_kind: "agent",
          sender_agent_id: "a1",
          sender_name: "Scout",
          content: [{ type: "text", text: "hi @Ana" }],
        }),
      ],
    });
    expect(screen.getByText("Scout")).toBeTruthy();
    expect(screen.getByText("@Ana")).toBeTruthy();
  });
});

describe("the thread's header", () => {
  it("closes the thread", () => {
    useChatSidePanel.getState().openThread("root");
    render(<ChatThreadHeader channelName="#general" />);
    fireEvent.click(screen.getByRole("button", { name: "Close thread" }));
    expect(useChatSidePanel.getState().threadRootId).toBe("");
  });
});
