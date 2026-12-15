import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";
import { resetSpacesAccountState, useSpacesStore } from "./use_spaces_store";
import { readRealtimeCursor } from "@/features/spaces/api/realtime_cursor";
import {
  leaveViewingPlace,
  sendAgentStatuses,
  setViewingPlace,
} from "./create_spaces_realtime_actions";
import { useMemberAgents } from "./member_agents";
import {
  onRealtimeMessage,
  onRealtimeOpen,
  sendRealtimeMessage,
} from "@/api/realtime/realtime_extras";
import { spaceTypingScopeKey } from "./realtime_types";
import { useSpacesConnection } from "./spaces_connection";
import { spacesResyncEvent } from "./spaces_resync";
import { useVoicePresence, watchVoicePresence } from "./voice_presence";

const api = vi.hoisted(() => ({
  realtimeTicket: vi.fn(),
  snapshot: vi.fn(),
  members: vi.fn(),
  messages: vi.fn(),
  nodes: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", () => ({
  resolveSpacesAPIBase: vi.fn(async () => "https://spaces.test/api/"),
  spaceRequest: vi.fn(),
  SpaceRequestError: class SpaceRequestError extends Error {
    constructor(
      message: string,
      readonly status: number,
    ) {
      super(message);
    }
  },
  spacesAPI: api,
}));

class FakeWebSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSED = 3;
  static instances: FakeWebSocket[] = [];

  readyState = FakeWebSocket.CONNECTING;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;

  constructor(readonly url: string) {
    FakeWebSocket.instances.push(this);
  }

  send(payload: string) {
    this.sent.push(JSON.parse(payload));
  }

  open() {
    this.readyState = FakeWebSocket.OPEN;
    this.onopen?.();
  }

  close() {
    if (this.readyState === FakeWebSocket.CLOSED) return;
    this.readyState = FakeWebSocket.CLOSED;
    this.onclose?.();
  }

  message(data: unknown) {
    this.onmessage?.({ data: JSON.stringify(data) });
  }

  sentOf(type: string) {
    return this.sent.filter((payload) => payload.type === type);
  }
}

function space(id: string): Space {
  return {
    id,
    owner_user_id: "owner",
    name: id,
    role: "owner",
    member_count: 1,
    pending_count: 0,
    is_shared: true,
    created_at: "2026-07-15T00:00:00Z",
    updated_at: "2026-07-15T00:00:00Z",
  };
}

async function flush() {
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
}

async function connected(account = "me") {
  await useSpacesStore.getState().connectRealtime(account);
  const socket = FakeWebSocket.instances.at(-1)!;
  socket.open();
  return socket;
}

describe("the Spaces realtime connection", () => {
  beforeEach(() => {
    resetSpacesAccountState();
    Object.values(api).forEach((mock) => mock.mockReset());
    api.realtimeTicket.mockResolvedValue({ ticket: "t", expires_in: 60 });
    api.snapshot.mockResolvedValue({ spaces: [space("s1")], invitations: [], limits: null });
    api.members.mockResolvedValue({ members: [] });
    api.messages.mockResolvedValue({ messages: [] });
    api.nodes.mockResolvedValue({ nodes: [] });
    FakeWebSocket.instances = [];
    vi.stubGlobal("WebSocket", FakeWebSocket);
  });

  afterEach(() => {
    setViewingPlace(null);
    resetSpacesAccountState();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("opens a secure socket to the server's realtime address and says it is connected", async () => {
    expect(useSpacesConnection.getState().state).toBe("off");
    const pending = useSpacesStore.getState().connectRealtime("  me  ");
    expect(useSpacesConnection.getState().state).toBe("connecting");
    await pending;
    expect(FakeWebSocket.instances[0].url).toBe("wss://spaces.test/api/realtime?ticket=t");
    FakeWebSocket.instances[0].open();
    expect(useSpacesConnection.getState().state).toBe("connected");
  });

  it("does nothing for a blank account", async () => {
    await useSpacesStore.getState().connectRealtime("   ");
    expect(api.realtimeTicket).not.toHaveBeenCalled();
  });

  it("does not open a second socket while one is open", async () => {
    await connected();
    await useSpacesStore.getState().connectRealtime("me");
    expect(FakeWebSocket.instances).toHaveLength(1);
  });

  it("loads the Space list when the socket opens before any list is shown", async () => {
    useSpacesStore.setState({ snapshotReady: false, loading: false });
    await connected();
    await flush();
    expect(api.snapshot).toHaveBeenCalled();
  });

  it("shows who is viewing each Space", async () => {
    const socket = await connected();
    socket.message({
      type: "presence",
      space_id: "s1",
      viewers: [{ user_id: "u2", active: true }],
    });
    expect(useSpacesStore.getState().presenceBySpace.s1).toEqual([{ user_id: "u2", active: true }]);
  });

  it("keeps what each member's agents are doing", async () => {
    const socket = await connected();
    const agents = [{ id: "a1", name: "Scout", state: "working", doing: "web" }];
    socket.message({ type: "agents", space_id: "s1", user_id: "u2", agents });
    expect(useMemberAgents.getState().bySpace.s1.u2.agents).toEqual(agents);
  });

  it("shows someone typing until they stop or a few seconds pass", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    const key = spaceTypingScopeKey("s1", "c1");
    const typing = { type: "typing", space_id: "s1", conversation_id: "c1", user_id: "u2" };

    socket.message({ ...typing, active: true });
    expect(Object.keys(useSpacesStore.getState().typingByConversation[key])).toEqual(["u2"]);
    socket.message({ ...typing, active: false });
    expect(useSpacesStore.getState().typingByConversation[key]).toEqual({});

    socket.message({ ...typing, active: true });
    await vi.advanceTimersByTimeAsync(4_100);
    expect(useSpacesStore.getState().typingByConversation[key]).toEqual({});
  });

  it("ignores a stop for someone who wasn't typing", async () => {
    const socket = await connected();
    const before = useSpacesStore.getState().typingByConversation;
    socket.message({
      type: "typing",
      space_id: "s1",
      conversation_id: "",
      user_id: "u9",
      active: false,
    });
    expect(useSpacesStore.getState().typingByConversation).toBe(before);
  });

  it("hands other messages to whoever listens for them, and ignores garbage", async () => {
    const heard = vi.fn();
    const stop = onRealtimeMessage("custom.thing", heard);
    const socket = await connected();
    socket.message({ type: "custom.thing", value: 1 });
    socket.onmessage?.({ data: "not json" });
    stop();
    socket.message({ type: "custom.thing", value: 2 });
    expect(heard).toHaveBeenCalledTimes(1);
    expect(heard).toHaveBeenCalledWith({ type: "custom.thing", value: 1 });
  });

  it("applies live events and moves the cursor", async () => {
    const notes = vi.fn();
    window.addEventListener("misty:space-note-event", notes);
    const socket = await connected();
    socket.message({
      type: "event",
      event: { id: 9, space_id: "s1", type: "note.updated", payload: {}, created_at: "" },
    });
    await flush();
    window.removeEventListener("misty:space-note-event", notes);
    expect(notes).toHaveBeenCalledTimes(1);
    expect(readRealtimeCursor("me")).toBe(9);
  });

  it("replays missed events and resyncs when the server says the gap is too wide", async () => {
    const resynced = vi.fn();
    window.addEventListener(spacesResyncEvent, resynced);
    const socket = await connected();
    await flush();
    api.snapshot.mockClear();
    socket.message({
      type: "replay",
      events: [{ id: 4, space_id: "s1", type: "note.updated", payload: {}, created_at: "" }],
      resync_required: true,
      newest_event_id: 40,
    });
    await flush();
    window.removeEventListener(spacesResyncEvent, resynced);
    expect(readRealtimeCursor("me")).toBe(40);
    expect(api.snapshot).toHaveBeenCalled();
    expect(resynced).toHaveBeenCalled();
  });

  it.each(["friends.changed", "direct.changed", "library.changed", "personal_agent.changed"])(
    "delivers %s to Home without refreshing Spaces",
    async (action) => {
      const socket = await connected();
      await flush();
      api.snapshot.mockClear();
      const receive = vi.fn();
      const off = onRealtimeMessage("control", receive);
      try {
        socket.message({ type: "control", action, space_id: "" });
        await flush();
        expect(receive).toHaveBeenCalledWith(expect.objectContaining({ action }));
        expect(api.snapshot).not.toHaveBeenCalled();
      } finally {
        off();
      }
    },
  );

  it("resyncs an empty replay that needs it and Space control messages", async () => {
    const socket = await connected();
    await flush();
    api.snapshot.mockClear();
    socket.message({ type: "replay", events: [], resync_required: true });
    await flush();
    expect(api.snapshot).toHaveBeenCalledTimes(1);
    await new Promise((done) => setTimeout(done, 1_600));
    socket.message({ type: "control", action: "member.removed", space_id: "s1" });
    await flush();
    expect(api.snapshot).toHaveBeenCalledTimes(2);
  });

  it("reloads what is open in each known Space on a resync", async () => {
    const socket = await connected();
    await flush();
    useSpacesStore.setState({
      spaces: [space("s1")],
      messagesBySpace: { s1: [] },
      membersBySpace: { s1: [], gone: [] },
      nodesBySpace: { s1: [] },
    });
    socket.message({ type: "control", action: "invitation.changed", space_id: "s1" });
    await flush();
    await new Promise((done) => setTimeout(done, 0));
    await flush();
    expect(api.messages).toHaveBeenCalledWith("s1", 0, expect.any(Function));
    expect(api.members).toHaveBeenCalledWith("s1", expect.any(Function));
    expect(api.members).not.toHaveBeenCalledWith("gone", expect.anything());
    expect(api.nodes).toHaveBeenCalledWith("s1", expect.any(Function));
  });

  it("forgets presence, typing and voice when the socket drops, then reconnects", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    socket.message({
      type: "presence",
      space_id: "s1",
      viewers: [{ user_id: "u2", active: true }],
    });
    socket.message({
      type: "typing",
      space_id: "s1",
      conversation_id: "",
      user_id: "u2",
      active: true,
    });
    useVoicePresence.setState({ bySpace: { s1: { v: ["u2"] } } });

    socket.onerror?.();
    expect(useSpacesConnection.getState().state).toBe("reconnecting");
    expect(useSpacesStore.getState().presenceBySpace).toEqual({});
    expect(useSpacesStore.getState().typingByConversation).toEqual({});
    expect(useVoicePresence.getState().bySpace).toEqual({});

    await vi.advanceTimersByTimeAsync(3_000);
    expect(FakeWebSocket.instances).toHaveLength(2);
  });

  it("shows the error and waits before asking again when the ticket is refused", async () => {
    vi.useFakeTimers();
    const { SpaceRequestError } = await import("@/features/spaces/api/api");
    api.realtimeTicket.mockRejectedValueOnce(new SpaceRequestError("Slow down", 429));
    await useSpacesStore.getState().connectRealtime("me");
    expect(useSpacesStore.getState().error).toBe("Slow down");
    expect(useSpacesConnection.getState().state).toBe("reconnecting");

    await useSpacesStore.getState().connectRealtime("me");
    expect(api.realtimeTicket).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(29_000);
    expect(api.realtimeTicket).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(2_500);
    expect(api.realtimeTicket).toHaveBeenCalledTimes(2);
  });

  it("closes the socket and turns off when disconnected", async () => {
    const socket = await connected();
    useSpacesStore.getState().disconnectRealtime();
    expect(socket.readyState).toBe(FakeWebSocket.CLOSED);
    expect(useSpacesConnection.getState().state).toBe("off");
  });

  it("drops a socket that opens after the account changed", async () => {
    await useSpacesStore.getState().connectRealtime("me");
    const stale = FakeWebSocket.instances[0];
    useSpacesStore.getState().disconnectRealtime();
    stale.readyState = FakeWebSocket.OPEN;
    stale.onopen?.();
    expect(stale.readyState).toBe(FakeWebSocket.CLOSED);
    expect(useSpacesConnection.getState().state).toBe("off");
  });

  it("switches to the new account's socket", async () => {
    const first = await connected("me");
    await useSpacesStore.getState().connectRealtime("other");
    expect(first.readyState).toBe(FakeWebSocket.CLOSED);
    expect(FakeWebSocket.instances).toHaveLength(2);
  });

  it("sends typing only while connected", async () => {
    useSpacesStore.getState().sendTyping("s1", "c1", true);
    const socket = await connected();
    useSpacesStore.getState().sendTyping("s1", "c1", true);
    expect(socket.sentOf("typing")).toEqual([
      { type: "typing", space_id: "s1", conversation_id: "c1", active: true },
    ]);
  });

  it("sends the person's agents' statuses only while connected", async () => {
    const agents = [{ id: "a1", name: "Scout", state: "resting" as const, doing: "" }];
    sendAgentStatuses("s1", agents);
    const socket = await connected();
    sendAgentStatuses("s1", agents);
    expect(socket.sentOf("agents")).toEqual([{ type: "agents", space_id: "s1", agents }]);
  });

  it("says which Space and place the person is viewing", async () => {
    const socket = await connected();
    useSpacesStore.getState().setViewingSpace("s1");
    useSpacesStore.getState().setViewingSpace("s1");
    setViewingPlace({ spaceId: "s1", place: "app", itemId: "doc" });
    setViewingPlace({ spaceId: "s1", place: "app", itemId: "doc" });
    leaveViewingPlace("app", "other-doc");
    leaveViewingPlace("app", "doc");
    const viewing = socket.sentOf("viewing");
    expect(viewing).toHaveLength(3);
    expect(viewing[0]).toMatchObject({ space_id: "s1" });
    expect(viewing[0]).not.toHaveProperty("place");
    expect(viewing[1]).toMatchObject({ space_id: "s1", place: "app", item_id: "doc" });
    expect(viewing[2]).not.toHaveProperty("place");
  });

  it("re-sends what the person is viewing when a socket opens", async () => {
    setViewingPlace({ spaceId: "s1", place: "app" });
    const socket = await connected();
    expect(socket.sentOf("viewing")).toEqual([
      expect.objectContaining({ space_id: "s1", place: "app", item_id: "" }),
    ]);
  });

  it("asks for voice channels of watched Spaces when the socket opens", async () => {
    const stop = watchVoicePresence("s1");
    const opened = vi.fn();
    const off = onRealtimeOpen(opened);
    const socket = await connected();
    off();
    expect(opened).toHaveBeenCalled();
    expect(socket.sentOf("voice.sync")).toEqual([{ type: "voice.sync", space_id: "s1" }]);
    expect(sendRealtimeMessage({ type: "ping" })).toBe(true);
    stop();
    stop();
  });

  it("reconnects right away when the network comes back while disconnected", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    socket.close();
    expect(FakeWebSocket.instances).toHaveLength(1);
    window.dispatchEvent(new Event("online"));
    await vi.advanceTimersByTimeAsync(0);
    expect(FakeWebSocket.instances).toHaveLength(2);
  });

  it("probes an open socket after waking and closes it if nothing answers", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    useSpacesStore.setState({ spaces: [space("s1"), space("s2")] });
    await vi.advanceTimersByTimeAsync(50);
    useSpacesStore.getState().setViewingSpace("s2");
    window.dispatchEvent(new Event("online"));
    window.dispatchEvent(new Event("online"));
    expect(socket.sentOf("ping")).toHaveLength(1);
    expect(socket.sentOf("voice.sync")).toEqual([{ type: "voice.sync", space_id: "s2" }]);
    await vi.advanceTimersByTimeAsync(8_100);
    expect(socket.readyState).toBe(FakeWebSocket.CLOSED);
  });

  it("keeps a probed socket that answers", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    useSpacesStore.setState({ spaces: [space("s1")] });
    window.dispatchEvent(new Event("online"));
    expect(socket.sentOf("voice.sync")).toEqual([{ type: "voice.sync", space_id: "s1" }]);
    await vi.advanceTimersByTimeAsync(10);
    socket.message({ type: "pong" });
    await vi.advanceTimersByTimeAsync(8_100);
    expect(socket.readyState).toBe(FakeWebSocket.OPEN);
  });

  it("probes after the window comes back from a long time hidden", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    useSpacesStore.setState({ spaces: [space("s1")] });
    const visibility = vi.spyOn(document, "visibilityState", "get");
    visibility.mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(91_000);
    visibility.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(socket.sentOf("ping")).toHaveLength(1);
  });

  it("resyncs once, after a pause, when an event fails to apply", async () => {
    vi.useFakeTimers();
    const socket = await connected();
    await vi.advanceTimersByTimeAsync(0);
    useSpacesStore.setState({ spaces: [space("s1")], nodesBySpace: { s1: [] } });
    api.nodes.mockRejectedValue(new Error("broken"));
    api.snapshot.mockClear();
    socket.message({
      type: "event",
      event: { id: 70, space_id: "s1", type: "node.created", payload: {}, created_at: "" },
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(useSpacesStore.getState().error).toBe("broken");
    expect(api.snapshot).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1_100);
    expect(api.snapshot).toHaveBeenCalled();
  });
});
