import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => ({ invoke: vi.fn(() => Promise.resolve()) }));
vi.mock("@tauri-apps/api/core", () => tauri);
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
const spaces = vi.hoisted(() => {
  const state = {
    membersBySpace: {} as Record<string, { user_id: string; role_ids?: string[] }[]>,
    spaces: [{ id: "sp_1", name: "Studio" }],
  };
  return {
    state,
    useSpacesStore: { getState: () => state },
    isChatOnScreen: vi.fn(() => false),
    conversationPath: (spaceId: string, chat: { id: string }) => `/spaces/${spaceId}/c/${chat.id}`,
    spaceChatPath: (spaceId: string) => `/spaces/${spaceId}`,
  };
});
vi.mock("@/features/spaces", () => spaces);
const dms = vi.hoisted(() => ({
  peekDm: vi.fn((id: string) =>
    id === "dm_1"
      ? { id, kind: "direct" }
      : id === "group_1"
        ? { id, kind: "group", name: "Crew" }
        : undefined,
  ),
  dmName: (dm: { name?: string }) => dm.name ?? "Ana",
  dmPath: (id: string) => `/dms/${id}`,
}));
vi.mock("./direct_data", () => dms);
const sounds = vi.hoisted(() => ({ playCallSound: vi.fn() }));
vi.mock("./calls/call_sounds", () => sounds);
const status = vi.hoisted(() => ({ isDoNotDisturb: vi.fn(() => false) }));
vi.mock("./status_store", () => status);

import { useMessageNotices } from "@/shared/lib/message_notices";
import { MessageNotifier } from "./MessageNotifier";

let next = 0;
const id = () => `msg_${++next}`;

function arrive(detail: Record<string, unknown>) {
  window.dispatchEvent(new CustomEvent("misty:space-message-event", { detail }));
}

function created(spaceId: string, payload: Record<string, unknown>, more = {}) {
  arrive({ spaceId, event: { type: "message.created", payload }, ...more });
}

const notices = () =>
  tauri.invoke.mock.calls
    .filter((call) => (call as unknown[])[0] === "chat_message_notify")
    .map((call) => (call as unknown[])[1]);

const text = (value: string) => [{ type: "text", text: value }];
const mention = (userId: string) => [
  { type: "text", text: "hey " },
  { type: "mention", label: "me", user_id: userId },
];

beforeEach(() => {
  tauri.invoke.mockClear();
  sounds.playCallSound.mockClear();
  spaces.isChatOnScreen.mockReturnValue(false);
  status.isDoNotDisturb.mockReturnValue(false);
  vi.spyOn(document, "hasFocus").mockReturnValue(false);
  useMessageNotices.getState().set({
    direct: true,
    spaces: "mentions",
    sound: true,
    badge: true,
    muted: [],
  });
});

afterEach(() => {
  cleanup();
  spaces.state.membersBySpace = {};
});

describe("message notifications", () => {
  it("notifies a direct message with the sender as the title and plays the sound", () => {
    render(<MessageNotifier accountId="me" />);
    const messageId = id();
    created("dm_1", {
      id: messageId,
      sender_user_id: "ana",
      sender_name: "Ana",
      content: text("Hi   there"),
    });
    expect(sounds.playCallSound).toHaveBeenCalledWith("message");
    expect(notices().at(-1)).toEqual({
      messageId,
      title: "Ana",
      body: "Hi there",
      route: "/dms/dm_1",
    });
  });

  it("names the group in a group message, and notifies each message only once", () => {
    render(<MessageNotifier accountId="me" />);
    const messageId = id();
    const payload = { id: messageId, sender_user_id: "ben", sender_name: "", content: text("yo") };
    created("group_1", payload);
    created("group_1", payload);
    expect(notices()).toHaveLength(1);
    expect(notices().at(-1)).toEqual(expect.objectContaining({ title: "Someone in Crew" }));
  });

  it("stays quiet for my own messages, system ones, quiet events and other event types", () => {
    render(<MessageNotifier accountId="me" />);
    created("dm_1", { id: id(), sender_user_id: "me", content: text("mine") });
    created("dm_1", { id: id(), sender_user_id: "sys", sender_kind: "system" });
    created("dm_1", { id: id(), sender_user_id: "ana" }, { quiet: true });
    created("dm_1", { id: id(), sender_user_id: 7 });
    arrive({ spaceId: "dm_1", event: { type: "message.deleted", payload: { id: id() } } });
    arrive({ event: { type: "message.created", payload: { id: id() } } });
    expect(notices()).toHaveLength(0);
  });

  it("stays quiet in Do not disturb, for muted DMs, or with direct notices off", () => {
    render(<MessageNotifier accountId="me" />);
    status.isDoNotDisturb.mockReturnValue(true);
    created("dm_1", { id: id(), sender_user_id: "ana", content: text("a") });
    status.isDoNotDisturb.mockReturnValue(false);
    useMessageNotices.getState().set((current) => ({ ...current, muted: ["dm_1"] }));
    created("dm_1", { id: id(), sender_user_id: "ana", content: text("b") });
    useMessageNotices.getState().set((current) => ({ ...current, muted: [], direct: false }));
    created("dm_1", { id: id(), sender_user_id: "ana", content: text("c") });
    expect(notices()).toHaveLength(0);
  });

  it("in a Space, notifies only mentions by default, by name or by role", () => {
    spaces.state.membersBySpace = { sp_1: [{ user_id: "me", role_ids: ["mods"] }] };
    render(<MessageNotifier accountId="me" />);
    created("sp_1", { id: id(), sender_user_id: "ana", sender_name: "Ana", content: text("x") });
    expect(notices()).toHaveLength(0);
    created(
      "sp_1",
      { id: id(), sender_user_id: "ana", sender_name: "Ana", content: mention("me") },
      { conversationId: "c_9" },
    );
    expect(notices().at(-1)).toEqual(
      expect.objectContaining({
        title: "Ana in Studio",
        body: "hey @me",
        route: "/spaces/sp_1/c/c_9",
      }),
    );
    created("sp_9", {
      id: id(),
      sender_user_id: "ana",
      sender_name: "Ana",
      content: [{ type: "mention", label: "Mods", role_id: "mods" }],
    });
    expect(notices()).toHaveLength(1);
    spaces.state.membersBySpace = { sp_9: [{ user_id: "me", role_ids: ["mods"] }] };
    created("sp_9", {
      id: id(),
      sender_user_id: "ana",
      sender_name: "Ana",
      content: [{ type: "mention", label: "Mods", role_id: "mods" }],
    });
    expect(notices().at(-1)).toEqual(
      expect.objectContaining({ title: "Ana", route: "/spaces/sp_9" }),
    );
  });

  it("follows the Space setting: everything, nothing, or not in a muted chat", () => {
    render(<MessageNotifier accountId="me" />);
    useMessageNotices.getState().set((current) => ({ ...current, spaces: "all" }));
    created("sp_1", { id: id(), sender_user_id: "ana", content: text("x") });
    expect(notices()).toHaveLength(1);
    useMessageNotices.getState().set((current) => ({ ...current, muted: ["sp_1"] }));
    created("sp_1", { id: id(), sender_user_id: "ana", content: text("x") });
    expect(notices()).toHaveLength(1);
    useMessageNotices.getState().set((current) => ({ ...current, spaces: "off", muted: [] }));
    created("sp_1", { id: id(), sender_user_id: "ana", content: mention("me") });
    expect(notices()).toHaveLength(1);
  });

  it("notifies an edit only when it now mentions me", () => {
    render(<MessageNotifier accountId="me" />);
    const messageId = id();
    const edit = (content: unknown) =>
      arrive({
        spaceId: "dm_1",
        event: {
          type: "message.updated",
          payload: { message_id: messageId, sender_user_id: "ana", content },
        },
      });
    edit(text("plain"));
    expect(notices()).toHaveLength(0);
    edit(mention("me"));
    expect(notices()).toHaveLength(1);
  });

  it("only plays the sound while the window has focus, and nothing while the chat is on screen", () => {
    render(<MessageNotifier accountId="me" />);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    created("dm_1", { id: id(), sender_user_id: "ana", content: text("x") });
    expect(sounds.playCallSound).toHaveBeenCalledTimes(1);
    expect(notices()).toHaveLength(0);
    spaces.isChatOnScreen.mockReturnValue(true);
    created("dm_1", { id: id(), sender_user_id: "ana", content: text("y") });
    expect(sounds.playCallSound).toHaveBeenCalledTimes(1);
  });

  it("stops listening once unmounted", () => {
    const { unmount } = render(<MessageNotifier accountId="me" />);
    unmount();
    created("dm_1", { id: id(), sender_user_id: "ana", content: text("x") });
    expect(notices()).toHaveLength(0);
  });
});
