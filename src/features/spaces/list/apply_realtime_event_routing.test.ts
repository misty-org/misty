import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceEvent, SpaceMember, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { resetRealtimeCursors } from "@/features/spaces/api/realtime_cursor";
import { applyRealtimeEventSafely, spaceTaskEvent } from "./apply_realtime_event";
import { resetCoalescedReloads } from "./coalesced_reload";
import { noteSpacesSnapshotLoaded } from "./spaces_snapshot_freshness";
import { spaceReadEvent } from "./spaces_resync";
import type { SpacesStore } from "./spaces_store_types";

const conversations = vi.hoisted(() => ({
  applySpaceChatReadMarker: vi.fn(),
  reloadSpaceConversations: vi.fn(async () => undefined),
  reloadSpaceConversationsForMessage: vi.fn(async () => undefined),
}));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => conversations);

const roles = vi.hoisted(() => ({ load: vi.fn(async () => undefined) }));
vi.mock("@/features/spaces/roles/space_roles_store", () => ({
  useSpaceRolesStore: { getState: () => roles },
}));

const me = vi.hoisted(() => ({ patchMe: vi.fn() }));
vi.mock("@/features/account/core", () => ({
  useUserStore: { getState: () => me },
}));

let accounts = 0;

function event(
  id: number,
  type: string,
  payload: Record<string, unknown> = {},
  patch: Partial<SpaceEvent> = {},
): SpaceEvent {
  return {
    id,
    space_id: "space-1",
    type,
    payload,
    created_at: "2026-07-15T00:00:00Z",
    ...patch,
  } as SpaceEvent;
}

function message(patch: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    seq: 1,
    id: "m1",
    space_id: "space-1",
    sender_user_id: "u2",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: "Hi" }],
    artifacts: [],
    created_at: "2026-07-15T00:00:00Z",
    ...patch,
  } as SpaceMessage;
}

function harness(initial: Partial<SpacesStore>) {
  const accountId = `routing-${(accounts += 1)}`;
  let state = {
    spaces: [],
    membersBySpace: {},
    messagesBySpace: {},
    nodesBySpace: {},
    error: null,
    load: vi.fn(async () => noteSpacesSnapshotLoaded(Date.now())),
    loadMembers: vi.fn(async () => undefined),
    loadMessages: vi.fn(async () => undefined),
    loadNodes: vi.fn(async () => undefined),
    ...initial,
  } as unknown as SpacesStore;
  const get = () => state;
  const set = (partial: Partial<SpacesStore> | ((s: SpacesStore) => Partial<SpacesStore>)) => {
    state = { ...state, ...(typeof partial === "function" ? partial(state) : partial) };
  };
  const scope = {
    currentAccountId: () => accountId,
    accountGeneration: () => 0,
    resync: vi.fn(async () => undefined),
    resyncAfterFailure: vi.fn(async () => undefined),
  };
  const apply = async (raised: SpaceEvent, quiet = false) => {
    applyRealtimeEventSafely(raised, accountId, get, set, scope, { quiet });
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
    await new Promise((done) => setTimeout(done, 0));
  };
  return { accountId, get, apply, scope };
}

function listen(name: string) {
  const heard: unknown[] = [];
  const handler = (raised: Event) => heard.push((raised as CustomEvent).detail);
  window.addEventListener(name, handler);
  cleanups.push(() => window.removeEventListener(name, handler));
  return heard;
}

const cleanups: (() => void)[] = [];

describe("routing realtime events", () => {
  beforeEach(() => {
    resetRealtimeCursors();
    resetCoalescedReloads();
    Object.values(conversations).forEach((mock) => mock.mockClear());
    roles.load.mockClear();
    me.patchMe.mockClear();
  });

  afterEach(() => {
    while (cleanups.length) cleanups.pop()?.();
  });

  it.each([
    ["artifact.changed", "misty:space-artifact-event"],
    ["channel.devices_changed", "misty:agent-thread-event"],
    ["agent_thread.updated", "misty:agent-thread-event"],
    ["task.created", spaceTaskEvent],
    ["project.updated", spaceTaskEvent],
    ["task_comment.created", spaceTaskEvent],
    ["task_label.deleted", spaceTaskEvent],
    ["conversation.created", "misty:space-conversation-event"],
    ["channel_category.updated", "misty:space-conversation-event"],
    ["note.updated", "misty:space-note-event"],
    ["member.requested", "misty:space-join-request-event"],
    ["member.request_decided", "misty:space-join-request-event"],
  ])("hands %s on to the page that shows it", async (type, page) => {
    const heard = listen(page);
    const { apply } = harness({});
    await apply(event(1, type));
    expect(heard).toHaveLength(1);
    expect((heard[0] as SpaceEvent).type).toBe(type);
  });

  it.each(["agent.added", "agent.updated", "agent.removed"])(
    "tells the Space's agent lists that %s happened",
    async (type) => {
      const heard = listen("misty:space-agents-changed");
      const { apply } = harness({});
      await apply(event(2, type));
      expect(heard).toEqual([{ spaceId: "space-1" }]);
    },
  );

  it("ignores events meant for another account", async () => {
    const heard = listen("misty:space-note-event");
    const { get, scope } = harness({});
    applyRealtimeEventSafely(event(3, "note.updated"), "someone-else", get, () => {}, scope);
    await Promise.resolve();
    expect(heard).toHaveLength(0);
  });

  it("ignores another person's read marker", async () => {
    const heard = listen(spaceReadEvent);
    const { apply } = harness({});
    await apply(event(4, "read.updated", { seq: 3 }, { actor_user_id: "other" }));
    expect(conversations.applySpaceChatReadMarker).not.toHaveBeenCalled();
    expect(heard).toHaveLength(0);
  });

  it("adds an arriving message to an open chat and reloads the channel list", async () => {
    const heard = listen("misty:space-message-event");
    const first = message();
    const arriving = message({ id: "m2", seq: 2 });
    const { apply, get } = harness({ messagesBySpace: { "space-1": [first] } });
    await apply(event(5, "message.created", { ...arriving }), true);
    expect(get().messagesBySpace["space-1"].map((m) => m.id)).toEqual(["m1", "m2"]);
    expect(conversations.reloadSpaceConversationsForMessage).toHaveBeenCalledWith("space-1");
    expect(heard).toMatchObject([{ spaceId: "space-1", conversationId: "", quiet: true }]);
  });

  it("leaves a closed chat alone when a message arrives", async () => {
    const { apply, get } = harness({});
    await apply(event(6, "message.created", { ...message() }));
    expect(get().messagesBySpace).toEqual({});
  });

  it("counts a thread reply on its root instead of listing it in the channel", async () => {
    const root = message({ id: "root", reply_count: 1 });
    const reply = message({ id: "r1", seq: 3, thread_root_id: "root", created_at: "later" });
    const { apply, get } = harness({ messagesBySpace: { "space-1": [root] } });
    await apply(event(7, "message.created", { ...reply }));
    const [shown] = get().messagesBySpace["space-1"];
    expect(get().messagesBySpace["space-1"]).toHaveLength(1);
    expect(shown.reply_count).toBe(2);
    expect(shown.last_reply_at).toBe("later");
    expect(conversations.reloadSpaceConversationsForMessage).not.toHaveBeenCalled();
  });

  it("removes a deleted message and takes its reply off the root", async () => {
    const heard = listen("misty:space-message-event");
    const root = message({ id: "root", reply_count: 2 });
    const reply = message({ id: "r1", seq: 2, thread_root_id: "root" });
    const { apply, get } = harness({ messagesBySpace: { "space-1": [root, reply] } });
    await apply(event(8, "message.deleted", { message_id: "r1", thread_root_id: "root" }));
    expect(get().messagesBySpace["space-1"]).toEqual([{ ...root, reply_count: 1 }]);
    expect(heard).toHaveLength(1);
  });

  it("patches an edited message in place", async () => {
    const { apply, get } = harness({ messagesBySpace: { "space-1": [message()] } });
    await apply(
      event(9, "message.updated", {
        message_id: "m1",
        content: [{ type: "text", text: "Edited" }],
        edited_at: "now",
      }),
    );
    const [shown] = get().messagesBySpace["space-1"];
    expect(shown.content).toEqual([{ type: "text", text: "Edited" }]);
    expect(shown.edited_at).toBe("now");
  });

  it("reloads the messages when an update can't be patched in place", async () => {
    const { apply, get } = harness({ messagesBySpace: { "space-1": [message()] } });
    await apply(event(10, "message.updated", { message_id: "m1" }));
    expect(get().loadMessages).toHaveBeenCalledWith("space-1");
  });

  it("leaves a conversation's messages to their own view", async () => {
    const { apply, get } = harness({ messagesBySpace: { "space-1": [message()] } });
    await apply(event(11, "message.deleted", { message_id: "m1", conversation_id: "dm" }));
    expect(get().messagesBySpace["space-1"]).toHaveLength(1);
  });

  it("reloads files only for a Space whose files are open", async () => {
    const open = harness({ nodesBySpace: { "space-1": [] } });
    await open.apply(event(12, "node.created"));
    expect(open.get().loadNodes).toHaveBeenCalledWith("space-1");

    const closed = harness({});
    await closed.apply(event(13, "node.created"));
    expect(closed.get().loadNodes).not.toHaveBeenCalled();
  });

  it("routes items by kind", async () => {
    const notes = listen("misty:space-note-event");
    const space = harness({ nodesBySpace: { "space-1": [] } });
    await space.apply(event(14, "item.updated", { kind: "note" }));
    await space.apply(event(15, "item.updated", { kind: "node" }));
    await space.apply(event(16, "item.updated", { kind: "other" }));
    expect(notes).toHaveLength(1);
    expect(space.get().loadNodes).toHaveBeenCalledTimes(1);
  });

  it("reloads roles, the Space list and its channels when roles change", async () => {
    const agents = listen("misty:space-agents-changed");
    const { apply, get } = harness({});
    await apply(event(17, "role.updated"));
    expect(roles.load).toHaveBeenCalledWith("space-1");
    expect(get().load).toHaveBeenCalledWith({ force: true });
    expect(conversations.reloadSpaceConversations).toHaveBeenCalledWith("space-1");
    expect(agents).toEqual([{ spaceId: "space-1" }]);
  });

  it("reloads the members when someone joins a Space the person is in", async () => {
    const { apply, get } = harness({ spaces: [{ id: "space-1" }] as SpacesStore["spaces"] });
    await apply(event(18, "member.joined", { user_id: "u9" }));
    expect(get().load).toHaveBeenCalled();
    expect(conversations.reloadSpaceConversations).toHaveBeenCalledWith("space-1");
    expect(get().loadMembers).toHaveBeenCalledWith("space-1");
  });

  it("tells the agent lists when the person's own membership changes", async () => {
    const agents = listen("misty:space-agents-changed");
    const space = harness({ spaces: [{ id: "space-1" }] as SpacesStore["spaces"] });
    await space.apply(event(19, "member.updated", { user_id: space.accountId }));
    expect(agents).toEqual([{ spaceId: "space-1" }]);
  });

  it("stops after reloading the list when the person is no longer in the Space", async () => {
    const { apply, get } = harness({});
    await apply(event(20, "member.left", { user_id: "u9" }));
    expect(get().load).toHaveBeenCalled();
    expect(get().loadMembers).not.toHaveBeenCalled();
  });

  it("shows a member's new avatar outline everywhere they appear", async () => {
    const decorations = listen("misty:avatar-decoration");
    const member = { user_id: "u9", name: "Ana" } as SpaceMember;
    const { apply, get } = harness({
      spaces: [{ id: "space-1" }] as SpacesStore["spaces"],
      membersBySpace: { "space-1": [member], "space-2": [{ user_id: "u3" } as SpaceMember] },
    });
    await apply(event(21, "member.updated", { user_id: "u9", avatar_decoration: "#aabbcc" }));
    expect(decorations).toHaveLength(1);
    expect(get().membersBySpace["space-1"][0]).toHaveProperty("avatar_decoration");
    expect(get().membersBySpace["space-2"][0]).not.toHaveProperty("avatar_decoration");
    expect(me.patchMe).not.toHaveBeenCalled();
  });

  it("patches the person's own profile when their own outline changes", async () => {
    const space = harness({ spaces: [{ id: "space-1" }] as SpacesStore["spaces"] });
    await space.apply(
      event(22, "member.updated", { user_id: space.accountId, avatar_decoration: null }),
    );
    expect(me.patchMe).toHaveBeenCalledTimes(1);
  });

  it("announces a Space's new picture and outline", async () => {
    const profiles = listen("misty:space-profile");
    const { apply, get } = harness({
      spaces: [{ id: "space-1" }, { id: "space-2" }] as SpacesStore["spaces"],
    });
    await apply(event(23, "space.updated", { avatar_version: 4, avatar_decoration: "#112233" }));
    expect(profiles).toHaveLength(1);
    expect(profiles[0]).toMatchObject({ spaceId: "space-1", avatar_version: 4 });
    expect(get().spaces[0]).toHaveProperty("avatar_decoration");
    expect(get().spaces[1]).not.toHaveProperty("avatar_decoration");
  });

  it("shows an error and resyncs when the Space list can't be reloaded", async () => {
    const { apply, get, scope } = harness({
      load: vi.fn(async () => {
        throw new Error("offline");
      }),
    } as Partial<SpacesStore>);
    await apply(event(24, "space.updated"));
    expect(get().error).toBeTruthy();
    expect(scope.resyncAfterFailure).toHaveBeenCalledTimes(1);
  });

  it("applies each event only once", async () => {
    const heard = listen("misty:space-note-event");
    const { apply } = harness({});
    await apply(event(25, "note.updated"));
    await apply(event(25, "note.updated"));
    expect(heard).toHaveLength(1);
  });
});
