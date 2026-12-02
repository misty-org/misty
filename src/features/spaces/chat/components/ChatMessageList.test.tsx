import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { openRouteEvent } from "@/shared/lib/open_route";
import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { ChatMessageList } from "./ChatMessageList";
import type { SpaceChatMessagesProps } from "./ChatMessages";
import { SpaceChatThread, type SpaceChatThreadProps } from "./SpaceChatThread";
import { usePinnedStore } from "./pinned_store";
import { handlers, message, rowOf } from "./chat_message_list.test_support";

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

describe("a chat's messages", () => {
  it("shows the messages with a day divider and marks where unread ones begin", () => {
    list({
      messages: [message("m1"), message("m2", { created_at: "2026-11-30T10:01:00Z" })],
      firstUnreadId: "m2",
    });
    expect(screen.getByText("text of m1")).toBeTruthy();
    expect(screen.getByText("text of m2")).toBeTruthy();
    expect(screen.getByText("New")).toBeTruthy();
  });

  it("welcomes people to an empty channel", () => {
    list({ messages: [], channel: { name: "general", private: false } });
    expect(screen.getByText("Welcome to #general")).toBeTruthy();
  });

  it("shows a custom welcome in place of the channel's", () => {
    list({ messages: [], welcome: <p>Say hi to Scout</p> });
    expect(screen.getByText("Say hi to Scout")).toBeTruthy();
  });

  it("asks someone who can write to start the conversation", () => {
    list({ messages: [] });
    expect(screen.getByText("Start the conversation")).toBeTruthy();
  });

  it("tells someone who can only read that they can't send", () => {
    list({ messages: [], canWrite: false });
    expect(
      screen.getByText("You can read this conversation, but you cannot send messages."),
    ).toBeTruthy();
  });

  it("opens a direct message with the other person's face and name", async () => {
    api.personAvatar.mockResolvedValue(new Blob(["x"]));
    const createUrl = vi.fn(() => "blob:face");
    Object.assign(URL, { createObjectURL: createUrl, revokeObjectURL: vi.fn() });
    useSpacesStore.setState({
      membersBySpace: { sp: [{ user_id: "bo", avatar_version: 3 }] },
    } as unknown as Partial<ReturnType<typeof useSpacesStore.getState>>);
    list({ messages: [], directRecipient: { userId: "bo", name: "Bo" } });
    expect(screen.getByText("Bo")).toBeTruthy();
    expect(
      screen.getByText("This is the beginning of your direct message history with Bo."),
    ).toBeTruthy();
    await waitFor(() => expect(api.personAvatar).toHaveBeenCalledWith("bo", 3));
    await waitFor(() => expect(createUrl).toHaveBeenCalled());
  });

  it("shows no welcome while older messages are still to come", () => {
    list({ hasOlderMessages: true, channel: { name: "general", private: true } });
    expect(screen.queryByText("Welcome to #general")).toBeNull();
  });

  it("reports a failed load and offers a retry", async () => {
    const { props } = list({ error: "Server down", messages: [] });
    await waitFor(() => expect(ui.notify).toHaveBeenCalled());
    const notice = ui.notify.mock.calls[0]![0] as { action: { onSelect(): void } };
    notice.action.onSelect();
    expect(props.onReload).toHaveBeenCalled();
    expect(screen.queryByText("Start the conversation")).toBeNull();
  });

  it("shows an agent at work in the channel it was asked in", () => {
    useMemberAgents.setState({
      bySpace: {
        sp: {
          ana: {
            at: Date.now(),
            agents: [
              {
                id: "a1",
                name: "Scout",
                state: "working",
                doing: "files",
                files: ["src/a.ts", "src/b.ts", "c.ts"],
              },
              { id: "a2", name: "", state: "needs-you", doing: "" },
              { id: "a3", name: "Idle", state: "resting", doing: "" },
            ],
          },
        },
      },
    });
    list({
      messages: [
        message("m1", {
          content: [
            { type: "mention", label: "@Scout", agent_id: "a1" },
            { type: "mention", label: "@Helper", agent_id: "a2" },
          ] as SpaceMessage["content"],
        }),
      ],
    });
    expect(screen.getByText("Changing a.ts, b.ts and 1 more")).toBeTruthy();
    expect(screen.getByText("Helper")).toBeTruthy();
    expect(screen.getByText("Waiting for its person")).toBeTruthy();
  });
});

describe("replies and what a message says", () => {
  it("shows what a reply answers and brings the original into view", () => {
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    list({
      messages: [
        message("m1", { content: [{ type: "text", text: "the   original" }] }),
        message("m2", { reply_to_message_id: "m1", sender_user_id: "bo", sender_name: "Bo" }),
      ],
    });
    fireEvent.click(screen.getByRole("button", { name: /@Ana/ }));
    expect(scrollIntoView).toHaveBeenCalled();
  });

  it("jumps further back for a reply to a message not loaded yet", () => {
    const { props } = list({
      hasOlderMessages: true,
      messages: [message("m2", { reply_to_message_id: "gone" })],
    });
    fireEvent.click(screen.getByRole("button", { name: "Show the original message" }));
    expect(props.onJumpToMessage).toHaveBeenCalledWith("gone");
  });

  it("names a reply to an agent's message", () => {
    list({
      messages: [
        message("a1", {
          sender_kind: "agent",
          sender_agent_id: "bot",
          sender_name: "Scout",
          content: [{ type: "text", text: "found it" }],
        }),
        message("m2", { reply_to_message_id: "a1" }),
      ],
    });
    expect(screen.getByText("@Scout")).toBeTruthy();
  });

  it("draws links, user and role mentions, and an agent's @names", () => {
    useSpaceRolesStore.setState({
      bySpace: {
        sp: [{ id: "mods", name: "Moderators", color: "#ff0000", permissions: [] } as never],
      },
    });
    list({
      myRoleIds: ["mods"],
      messages: [
        message("m1", {
          content: [
            { type: "text", text: "see " },
            { type: "link", label: "the doc", url: "/spaces/sp/doc" },
            { type: "mention", label: "Me", user_id: "me" },
            { type: "mention", label: "mods", role_id: "mods" },
          ] as SpaceMessage["content"],
        }),
        message("a1", {
          sender_kind: "agent",
          sender_agent_id: "bot",
          sender_name: "Scout",
          content: [{ type: "text", text: "thanks @Ana Lopez for that" }],
        }),
      ],
    });
    expect(screen.getByRole("link", { name: "the doc" }).getAttribute("href")).toBe(
      "/spaces/sp/doc",
    );
    expect(screen.getByText("@Moderators")).toBeTruthy();
    expect(screen.getByText("@Ana Lopez")).toBeTruthy();
  });

  it("shows a handoff post as its card and an edited message as edited", () => {
    list({
      messages: [
        message("p1", { content: [{ type: "text", text: "Handoff:\nfinish the docs" }] }),
        message("e1", { edited_at: "2026-11-30T10:05:00Z" }),
      ],
    });
    expect(screen.getByText("handoff: finish the docs")).toBeTruthy();
    expect(screen.getByText(/edited/i)).toBeTruthy();
  });

  it("opens an artifact and downloads an attachment", () => {
    const opened: string[] = [];
    const listen = (event: Event) =>
      opened.push((event as CustomEvent<{ route: string }>).detail.route);
    window.addEventListener(openRouteEvent, listen);
    list({
      messages: [
        message("m1", {
          artifacts: [{ id: "art1", name: "plan.pdf" }],
          attachments: [{ id: "att1", display_name: "notes.txt" }],
        } as Partial<SpaceMessage>),
      ],
    });
    fireEvent.click(screen.getByRole("button", { name: "plan.pdf" }));
    fireEvent.click(screen.getByRole("button", { name: "notes.txt" }));
    window.removeEventListener(openRouteEvent, listen);
    expect(opened[0]).toContain("art1");
    expect(api.downloadAttachment).toHaveBeenCalledWith("sp", "att1", "notes.txt");
  });
});

describe("editing a message", () => {
  function editing(overrides: Partial<SpaceChatMessagesProps> = {}) {
    const own = message("mine", { sender_user_id: "me" });
    return list({ messages: [own], editingMessageId: "mine", editingText: "fixed", ...overrides });
  }

  it("types into the box, saves on Enter and cancels on Escape", () => {
    const { props } = editing();
    const box = screen.getByRole("textbox", { name: "Edit message" });
    fireEvent.change(box, { target: { value: "fixed!" } });
    expect(props.onEditingText).toHaveBeenCalledWith("fixed!");
    fireEvent.keyDown(box, { key: "Enter" });
    expect(props.onSaveEdited).toHaveBeenCalled();
    fireEvent.keyDown(box, { key: "Escape" });
    expect(props.onCancelEditing).toHaveBeenCalledWith("mine");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(props.onCancelEditing).toHaveBeenCalledTimes(2);
  });

  it("won't save an empty edit or cancel while saving", () => {
    const { props } = editing({ editingText: " ", editSaving: true });
    const box = screen.getByRole("textbox", { name: "Edit message" });
    fireEvent.keyDown(box, { key: "Enter" });
    fireEvent.keyDown(box, { key: "Escape" });
    expect(props.onSaveEdited).not.toHaveBeenCalled();
    expect(props.onCancelEditing).not.toHaveBeenCalled();
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("the chat thread around the list", () => {
  function thread(overrides: Partial<SpaceChatThreadProps> = {}) {
    const actions = {
      saveEdited: vi.fn(async () => undefined),
      retry: vi.fn(async () => undefined),
      toggleReaction: vi.fn(async () => undefined),
    };
    const store = { openNode: vi.fn(async () => undefined) };
    const props = {
      spaceId: "sp",
      access: { isOwner: false, canWriteMessages: true },
      scope: {
        messages: [
          message("m1", { reactions: [{ emoji: "👍", count: 1 }] } as Partial<SpaceMessage>),
        ],
        nodes: [],
        directRecipient: undefined,
      },
      store,
      editing: {
        editingMessageId: "",
        editingText: "",
        editSaving: false,
        setEditingText: vi.fn(),
        cancel: vi.fn(),
        begin: vi.fn(),
      },
      actions,
      suggestions: {},
      currentUserId: "me",
      error: "",
      setError: vi.fn(),
      loading: false,
      endRef: createRef(),
      scrollRef: createRef(),
      onScroll: vi.fn(),
      hasOlderMessages: false,
      onJumpToMessage: vi.fn(),
      onOpenPicker: vi.fn(),
      onBeginMention: vi.fn(),
      onReply: vi.fn(),
      onDelete: vi.fn(),
      onReload: vi.fn(),
      ...overrides,
    } as unknown as SpaceChatThreadProps;
    render(
      <MemoryRouter>
        <SpaceChatThread {...props} />
      </MemoryRouter>,
    );
    return { props, actions };
  }

  it("passes a reaction through to the message actions", () => {
    const { actions } = thread();
    fireEvent.click(screen.getByRole("button", { name: /👍/ }));
    expect(actions.toggleReaction).toHaveBeenCalledWith(
      expect.objectContaining({ id: "m1" }),
      "👍",
      false,
    );
  });

  it("retries a failed message through the message actions", async () => {
    const failed = message("f1", { local_delivery_state: "failed", sender_user_id: "me" });
    const { actions } = thread({ scope: { messages: [failed], nodes: [] } } as never);
    fireEvent.click(within(rowOf("text of f1")).getByRole("button", { name: "Retry" }));
    expect(actions.retry).toHaveBeenCalledWith(failed);
    await act(async () => undefined);
  });

  it("saves an edit through the message actions", () => {
    const own = message("mine", { sender_user_id: "me" });
    const { actions } = thread({
      scope: { messages: [own], nodes: [] },
      editing: {
        editingMessageId: "mine",
        editingText: "new",
        editSaving: false,
        setEditingText: vi.fn(),
        cancel: vi.fn(),
        begin: vi.fn(),
      },
    } as never);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(actions.saveEdited).toHaveBeenCalled();
  });
});
