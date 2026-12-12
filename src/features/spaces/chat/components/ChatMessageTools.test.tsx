import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMessage } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  personAvatar: vi.fn(),
  pinnedMessages: vi.fn(),
  pinMessage: vi.fn(),
  unpinMessage: vi.fn(),
  downloadAttachment: vi.fn(),
}));
const ui = vi.hoisted(() => ({ useNotice: vi.fn(), notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  useNotice: ui.useNotice,
  notify: ui.notify,
}));
vi.mock("@/features/files", () => ({
  LinkPreviews: () => null,
  FileNameIcon: () => null,
}));
vi.mock("@/features/spaces/handoffs/SpacePostCard", () => ({
  SpacePostCard: (props: { post: { kind: string; text: string } }) => (
    <div>{`${props.post.kind}: ${props.post.text}`}</div>
  ),
}));
vi.mock("@/features/spaces/chat/emoji/ChatEmojiPicker", () => ({
  ChatEmojiPicker: (props: { children: unknown; onSelect(emoji: string): void }) => (
    <>
      {props.children as never}
      <button type="button" onClick={() => props.onSelect("👍")}>
        Pick thumbs up
      </button>
    </>
  ),
  isJumbo: (text: string) => text === "🎉",
}));

import { useMemberAgents } from "@/features/spaces/list/member_agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { ChatMessageList } from "./ChatMessageList";
import type { SpaceChatMessagesProps } from "./ChatMessages";
import { usePinnedStore } from "./pinned_store";
import { handlers, message, openMore, rowOf } from "./chat_message_list.test_support";

function list(overrides: Partial<SpaceChatMessagesProps> = {}) {
  const props: SpaceChatMessagesProps = {
    error: "",
    loading: false,
    messages: [message("m1")],
    currentUserId: "me",
    isOwner: false,
    canWrite: true,
    editingMessageId: "",
    editingText: "",
    editSaving: false,
    nodes: [],
    spaceId: "sp",
    endRef: createRef(),
    scrollRef: createRef(),
    ...handlers(),
    ...overrides,
  } as SpaceChatMessagesProps;
  const view = render(
    <MemoryRouter>
      <ChatMessageList {...props} />
    </MemoryRouter>,
  );
  return { props, view };
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.personAvatar.mockRejectedValue(new Error("none"));
  api.pinnedMessages.mockResolvedValue([]);
  ui.useNotice.mockReset();
  ui.notify.mockReset();
  usePinnedStore.setState({ byChat: {} });
  useMemberAgents.setState({ bySpace: {} });
  useChatSidePanel.getState().reset();
  useSpacesStore.setState({
    spaces: [{ id: "sp", name: "Crew", role: "member", permissions: [] } as unknown as Space],
    membersBySpace: {},
  });
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
});

afterEach(cleanup);

describe("a message's tools", () => {
  it("replies to someone else's message and opens its thread", () => {
    const { props } = list();
    const row = rowOf("text of m1");
    fireEvent.click(within(row).getByRole("button", { name: "Reply" }));
    expect(props.onReply).toHaveBeenCalledWith("m1");
    fireEvent.click(within(row).getByRole("button", { name: "Create thread" }));
    expect(useChatSidePanel.getState().threadRootId).toBe("m1");
  });

  it("begins editing the person's own message", () => {
    const own = message("mine", { sender_user_id: "me", sender_name: "Me" });
    const { props } = list({ messages: [own] });
    fireEvent.click(within(rowOf("text of mine")).getByRole("button", { name: "Edit message" }));
    expect(props.onBeginEditing).toHaveBeenCalledWith(own);
  });

  it("reacts from the picker and toggles an existing reaction", () => {
    const reacted = message("m1", {
      reactions: [
        { emoji: "👍", count: 2, reacted_by_me: true },
        { emoji: "😂", count: 0 },
      ],
    } as Partial<SpaceMessage>);
    const { props } = list({ messages: [reacted] });
    const row = rowOf("text of m1");
    fireEvent.click(within(row).getAllByRole("button", { name: "Pick thumbs up" })[0]!);
    expect(props.onToggleReaction).toHaveBeenCalledWith(reacted, "👍", true);
    expect(within(row).queryByText("😂")).toBeNull();
  });

  it("copies the message's text and says so when the clipboard refuses", async () => {
    const writeText = vi.fn().mockRejectedValueOnce(new Error("denied"));
    Object.assign(navigator, { clipboard: { writeText } });
    const { props } = list({
      messages: [
        message("m1", {
          content: [
            { type: "text", text: "hi " },
            { type: "mention", label: "Bo", user_id: "bo" },
          ] as SpaceMessage["content"],
        }),
      ],
    });
    openMore(rowOf("hi"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy text" }));
    expect(writeText).toHaveBeenCalledWith("hi Bo");
    await waitFor(() =>
      expect(props.onError).toHaveBeenCalledWith(
        "Could not copy this message. Try selecting its text.",
      ),
    );
  });

  it("lets the owner delete anyone's message", async () => {
    const { props } = list({ isOwner: true });
    openMore(rowOf("text of m1"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete message" }));
    expect(props.onDelete).toHaveBeenCalledWith(expect.objectContaining({ id: "m1" }));
  });

  it("keeps Delete from a member on someone else's message", async () => {
    list();
    openMore(rowOf("text of m1"));
    await screen.findByRole("menuitem", { name: "Copy text" });
    expect(screen.queryByRole("menuitem", { name: "Delete message" })).toBeNull();
  });

  it("pins a message for someone who manages messages", async () => {
    api.pinMessage.mockResolvedValue(undefined);
    list({ canManageMessages: true });
    openMore(rowOf("text of m1"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Pin message" }));
    expect(api.pinMessage).toHaveBeenCalledWith("sp", "c", "m1");
  });

  it("offers the same tools on a right-click", async () => {
    list();
    fireEvent.contextMenu(rowOf("text of m1"));
    expect(await screen.findByRole("menuitem", { name: "Copy text" })).toBeTruthy();
  });

  it("offers only reading tools to someone who can't write", () => {
    list({ canWrite: false, messages: [message("m1"), message("m2", { reply_count: 2 })] });
    const row = rowOf("text of m1");
    expect(within(row).queryByRole("button", { name: "Reply" })).toBeNull();
    expect(within(row).queryByRole("button", { name: "Create thread" })).toBeNull();
    expect(within(rowOf("text of m2")).getByRole("button", { name: "Open thread" })).toBeTruthy();
  });

  it("follows the channel's own permissions for reactions and threads", () => {
    list({ canWrite: true, canReact: false, canCreateThreads: false });
    const row = rowOf("text of m1");
    expect(within(row).getByRole("button", { name: "Reply" })).toBeTruthy();
    expect(within(row).queryByRole("button", { name: "Add reaction" })).toBeNull();
    expect(within(row).queryByRole("button", { name: "Create thread" })).toBeNull();
  });

  it("opens the thread from its replies count", () => {
    list({ messages: [message("m1", { reply_count: 3 })] });
    fireEvent.click(screen.getByRole("button", { name: /3 replies/ }));
    expect(useChatSidePanel.getState().threadRootId).toBe("m1");
  });
});

describe("a message that wasn't sent", () => {
  it("raises a notice whose Retry sends it again, and offers Retry and Delete on the row", () => {
    const failed = message("f1", { sender_user_id: "me", local_delivery_state: "failed" });
    const { props } = list({ messages: [failed] });
    const [shown, notice] = ui.useNotice.mock.calls.at(-1)! as [
      boolean,
      { action: { onSelect(): void } },
    ];
    expect(shown).toBe(true);
    notice.action.onSelect();
    expect(props.onRetry).toHaveBeenCalledWith(failed);
    const row = rowOf("text of f1");
    fireEvent.click(within(row).getByRole("button", { name: "Retry" }));
    fireEvent.click(within(row).getByRole("button", { name: "Delete" }));
    expect(props.onRetry).toHaveBeenCalledTimes(2);
    expect(props.onDelete).toHaveBeenCalledWith(failed);
  });

  it("offers no tools while a message is still sending", () => {
    list({ messages: [message("s1", { local_delivery_state: "sending" })] });
    expect(within(rowOf("text of s1")).queryByRole("button", { name: "More" })).toBeNull();
  });
});
