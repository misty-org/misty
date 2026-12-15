import { personPortraits } from "@/shared/lib/person_portrait";
import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMember, SpaceMessage } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({ personAvatar: vi.fn(), threads: vi.fn() }));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: ui.notify,
}));

import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { showPicturePreview } from "@/shared/lib/picture_previews";
import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { useChatSidebarPreferences } from "@/features/spaces/chat/sidebar/chat_sidebar_preferences";
import { useChatBar } from "./ChatBarButtons";
import {
  formatChatMessageStamp,
  messageSenderOutline,
  useMemberAvatarUrls,
  useMemberOutlines,
} from "./ChatDisplay";
import { ConversationLoadState, ConversationUnavailable } from "./ConversationStates";
import { DeleteMessageDialog } from "./DeleteMessageDialog";
import { hasAnyAttachment, threadRootOf } from "./message_text";

function message(id: string, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq: 1,
    space_id: "sp",
    conversation_id: "c",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: `talk about ${id}` }],
    artifacts: [],
    reactions: [],
    created_at: "2026-11-30T10:00:00Z",
    ...extra,
  } as SpaceMessage;
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.personAvatar.mockRejectedValue(new Error("none"));
  api.threads.mockResolvedValue({ threads: [] });
  ui.notify.mockReset();
  useSpacesStore.setState({ spaces: [], membersBySpace: {} });
  useChatSidePanel.getState().reset();
});

afterEach(cleanup);

describe("the chat's bar", () => {
  function bar(extra: Partial<Parameters<typeof useChatBar>[0]> = {}) {
    return renderHook(() =>
      useChatBar({ spaceId: "sp", conversationId: "c", muteId: "sp/c", ...extra }),
    );
  }
  const item = (result: { current: ReturnType<typeof useChatBar> }, id: string) =>
    result.current.actions.find((action) => action.id === id)!;

  beforeEach(() => {
    useChatSidebarPreferences.setState({ value: {} } as never);
    useMessageNotices.setState({
      value: { spaces: "mentions", sound: true, badge: true, muted: [] },
    } as never);
  });

  it("toggles the pinned messages", () => {
    const { result } = bar();
    act(() => item(result, "pinned").onSelect?.());
    expect(useChatSidePanel.getState().pinnedOpen).toBe(true);
    act(() => item(result, "pinned").onSelect?.());
    expect(useChatSidePanel.getState().pinnedOpen).toBe(false);
  });

  it("hides and shows the members, remembering the choice", () => {
    const { result } = bar({ side: { label: "Profile", icon: (() => null) as never } });
    expect(item(result, "side").label).toBe("Profile");
    expect(item(result, "side").pressed).toBe(true);
    act(() => item(result, "side").onSelect?.());
    expect(useChatSidebarPreferences.getState().value.hideMembers).toBe(true);
    expect(item(result, "side").pressed).toBe(false);
  });

  it("mutes this chat, and says when the whole Space is muted", () => {
    const { result } = bar();
    expect(item(result, "mute").label).toBe("Mute notifications");
    act(() => item(result, "mute").onSelect?.());
    expect(useMessageNotices.getState().value.muted).toContain("sp/c");
    expect(item(result, "mute").label).toBe("Unmute notifications");
    act(() => useMessageNotices.getState().set((current) => ({ ...current, muted: ["sp"] })));
    expect(item(result, "mute").label).toBe("Muted with the Space");
    expect(item(result, "mute").disabled).toBe(true);
  });
});

describe("a conversation that isn't there", () => {
  it("offers Try again when it couldn't load", () => {
    const onRetry = vi.fn();
    render(<ConversationLoadState error="Server down" onRetry={onRetry} />);
    expect(screen.getByText("Server down")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalled();
  });

  it("shows the loader while it loads", () => {
    render(<ConversationLoadState error="" onRetry={vi.fn()} />);
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("goes back to chat when it isn't available", () => {
    const onBack = vi.fn();
    render(<ConversationUnavailable onBack={onBack} />);
    fireEvent.click(screen.getByRole("button", { name: "Back to chat" }));
    expect(onBack).toHaveBeenCalled();
  });
});

describe("deleting a message", () => {
  it("asks first and deletes on confirm", () => {
    const onConfirm = vi.fn();
    const onOpenChange = vi.fn();
    render(<DeleteMessageDialog open onOpenChange={onOpenChange} onConfirm={onConfirm} />);
    expect(screen.getByText("Delete this message?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Delete message" }));
    expect(onConfirm).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

describe("faces and stamps beside messages", () => {
  it("says today, yesterday or the date", () => {
    const now = new Date("2026-11-30T15:00:00");
    expect(formatChatMessageStamp(new Date("2026-11-30T09:00:00").toISOString(), now)).toMatch(
      /^Today at /,
    );
    expect(formatChatMessageStamp(new Date("2026-11-29T09:00:00").toISOString(), now)).toMatch(
      /^Yesterday at /,
    );
    expect(formatChatMessageStamp(new Date("2026-11-01T09:00:00").toISOString(), now)).not.toMatch(
      /Today|Yesterday/,
    );
  });

  it("takes a face's outline from the member, or the message when they've left", () => {
    useSpacesStore.setState({
      membersBySpace: {
        sp: [
          {
            user_id: "ana",
            name: "Ana",
            avatar_decoration: { outline: "#112233" },
          } as unknown as SpaceMember,
        ],
      },
    });
    const messages = [
      message("m1"),
      message("m2", {
        sender_user_id: "gone",
        sender_avatar_decoration: { outline: "#445566" },
      } as Partial<SpaceMessage>),
      message("m3", { sender_user_id: "plain" }),
      message("m4", { sender_kind: "agent", sender_user_id: "bot" }),
    ];
    const { result } = renderHook(() => useMemberOutlines("sp", messages));
    expect(result.current.get("ana")).toBe("#112233");
    expect(result.current.get("gone")).toBe("#445566");
    expect(result.current.has("plain")).toBe(false);
    expect(
      messageSenderOutline(
        message("x", { origin: { author_avatar_url: "u" } } as Partial<SpaceMessage>),
      ),
    ).toBeUndefined();
  });

  it("fetches each sender's picture once by version and prefers a fresh preview", async () => {
    api.personAvatar.mockResolvedValue(new Blob(["face"]));
    Object.assign(URL, { createObjectURL: vi.fn(() => "blob:pic"), revokeObjectURL: vi.fn() });
    useSpacesStore.setState({
      membersBySpace: {
        sp: [
          { user_id: "ana", name: "Ana", avatar_version: 3 } as unknown as SpaceMember,
          {
            user_id: "none",
            name: "N",
            avatar_version: 0,
            portrait_slot: 0,
          } as unknown as SpaceMember,
        ],
      },
    });
    const messages = [
      message("m1"),
      message("m2", { sender_user_id: "left", sender_avatar_version: 2 }),
      message("m3", { sender_user_id: "left", sender_avatar_version: 1 }),
      message("m4", { sender_user_id: "none" }),
    ];
    const { result } = renderHook(() => useMemberAvatarUrls("sp", messages));
    await waitFor(() => expect(result.current.get("ana")).toBeTruthy());
    await waitFor(() => expect(result.current.get("left")).toBeTruthy());
    expect(api.personAvatar).toHaveBeenCalledWith("ana", expect.any(Number));
    expect(result.current.get("none")).toBe(personPortraits[0]);
    expect(api.personAvatar).not.toHaveBeenCalledWith("none", expect.anything());
    act(() => showPicturePreview("person:none", "blob:temp"));
    expect(result.current.get("none")).toBe("blob:temp");
    act(() => showPicturePreview("person:ana", "blob:preview"));
    expect(result.current.get("ana")).toBe("blob:preview");
  });

  it("knows a message's attachments and its thread's root", () => {
    expect(hasAnyAttachment(undefined)).toBe(false);
    expect(
      hasAnyAttachment(message("a", { attachments: [{ id: "x" }] } as Partial<SpaceMessage>)),
    ).toBe(true);
    const byId = new Map([
      ["a", { id: "a" }],
      ["b", { id: "b", reply_to_message_id: "a" }],
    ]);
    expect(threadRootOf({ id: "c", reply_to_message_id: "b" }, byId)).toBe("a");
    const loop = new Map([
      ["x", { id: "x", reply_to_message_id: "y" }],
      ["y", { id: "y", reply_to_message_id: "x" }],
    ]);
    expect(["x", "y"]).toContain(threadRootOf({ id: "x", reply_to_message_id: "y" }, loop));
  });
});
