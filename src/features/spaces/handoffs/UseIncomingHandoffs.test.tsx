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
import { TooltipProvider } from "@misty/ui";

const stores = vi.hoisted(() => ({
  user: null as unknown as { setState(state: object): void },
  spaces: null as unknown as { setState(state: object): void },
  agents: null as unknown as { setState(state: object): void },
  settings: new Map<string, unknown>(),
}));

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async (command: string, args?: { scope?: string; document?: unknown }) => {
    if (command === "settings_session_state")
      return { state: stores.settings.get(args!.scope!) ?? null, revision: 0 };
    if (command === "settings_session_commit") {
      stores.settings.set(args!.scope!, args!.document);
      return null;
    }
    return null;
  }),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/account/core", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({ me: { id: "me" } as unknown }));
  stores.user = store;
  return { useUserStore: store };
});
vi.mock("@/features/spaces/list/use_spaces_store", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({ referenceOnly: false, messagesBySpace: {} as object }));
  stores.spaces = store;
  return { useSpacesStore: store };
});
vi.mock("@/features/spaces/api/api", () => ({
  spacesAPI: { directMessages: vi.fn(), members: vi.fn(), messages: vi.fn() },
}));
vi.mock("@/features/agents", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({
    agents: [] as { id: string; name: string; enabled: boolean }[],
    accountId: "acct",
    load: vi.fn(async () => undefined),
  }));
  stores.agents = store;
  return {
    usePersonalAgentsStore: store,
    agentAccountId: () => "acct",
    draftRequestForAgent: vi.fn(),
  };
});

import { draftRequestForAgent } from "@/features/agents";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { markHandoffHandled, useHandledHandoffs } from "./handled_handoffs";
import { SpacePostCard } from "./SpacePostCard";
import { handoffBody, readSpacePost } from "./space_posts";
import { useIncomingHandoffs } from "./use_incoming_handoffs";

const api = vi.mocked(spacesAPI);
let next = 0;

function message(text: string, more: Partial<SpaceMessage> = {}): SpaceMessage {
  next += 1;
  return {
    seq: next,
    id: `m${next}`,
    space_id: "s1",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text }],
    artifacts: [],
    created_at: `2026-11-0${next % 9}T00:00:00Z`,
    ...more,
  };
}

let space = 0;
let spaceId = "";

beforeEach(() => {
  vi.clearAllMocks();
  space += 1;
  spaceId = `space-${space}`;
  stores.user.setState({ me: { id: "me" } });
  stores.spaces.setState({ referenceOnly: false, messagesBySpace: {} });
  stores.agents.setState({ agents: [], accountId: "acct" });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("handled handoffs", () => {
  it("remembers which handoffs the person answered, per Space", async () => {
    const { result } = renderHook(() => useHandledHandoffs("me", spaceId));
    expect(result.current).toEqual([]);
    act(() => {
      markHandoffHandled("me", spaceId, "h1");
      markHandoffHandled("me", spaceId, "h1");
      markHandoffHandled("", spaceId, "h2");
    });
    await waitFor(() => expect(result.current).toEqual(["h1"]));
    const other = renderHook(() => useHandledHandoffs("me", `${spaceId}-other`));
    expect(other.result.current).toEqual([]);
    const nobody = renderHook(() => useHandledHandoffs("", spaceId));
    expect(nobody.result.current).toEqual([]);
  });

  it("moves what an older version kept in this browser", async () => {
    localStorage.setItem(
      `misty.handoffs.handled.me.${spaceId}`,
      JSON.stringify(["old1", 3, "old2"]),
    );
    const { result } = renderHook(() => useHandledHandoffs("me", spaceId));
    await waitFor(() => expect(result.current).toEqual(["old1", "old2"]));
    expect(localStorage.getItem(`misty.handoffs.handled.me.${spaceId}`)).toBeNull();
    localStorage.setItem(`misty.handoffs.handled.me.${spaceId}x`, "not json");
    renderHook(() => useHandledHandoffs("me", `${spaceId}x`));
    expect(localStorage.getItem(`misty.handoffs.handled.me.${spaceId}x`)).toBe("not json");
  });
});

describe("useIncomingHandoffs", () => {
  it("gathers handoffs for the person from direct messages and the Space's chat, newest first", async () => {
    const direct = message(handoffBody("From a DM"), { created_at: "2026-11-05T00:00:00Z" });
    const mentioned = message("", {
      content: [
        { type: "text", text: "Handoff: For you " },
        { type: "mention", user_id: "me", label: "Me" } as never,
      ],
      created_at: "2026-11-06T00:00:00Z",
    });
    const notForMe = message(handoffBody("Someone else's"));
    api.directMessages.mockResolvedValue({
      dms: [
        { id: "dm1", kind: "direct", members: [{ user_id: "me" }, { user_id: "ana" }] },
        { id: "dm2", kind: "direct", members: [{ user_id: "me" }, { user_id: "stranger" }] },
        { id: "g1", kind: "group", members: [{ user_id: "me" }, { user_id: "ana" }] },
      ],
    } as never);
    api.members.mockResolvedValue({ members: [{ user_id: "me" }, { user_id: "ana" }] } as never);
    api.messages.mockResolvedValue({ messages: [direct] } as never);
    stores.spaces.setState({ messagesBySpace: { [spaceId]: [mentioned, notForMe] } });

    const { result } = renderHook(() => useIncomingHandoffs(spaceId));
    expect(result.current.handoffs).toBeUndefined();
    await waitFor(() => expect(result.current.handoffs).toBeDefined());
    expect(api.messages).toHaveBeenCalledTimes(1);
    expect(api.messages).toHaveBeenCalledWith("dm1");
    expect(result.current.me).toBe("me");
    expect(result.current.handoffs!.map((handoff) => handoff.text)).toEqual([
      "For you @Me",
      "From a DM",
    ]);

    act(() => markHandoffHandled("me", spaceId, direct.id));
    await waitFor(() => expect(result.current.handoffs).toHaveLength(1));
  });

  it("loads the direct messages again shortly after a message lands", async () => {
    api.directMessages.mockResolvedValue({ dms: [] } as never);
    api.members.mockResolvedValue({ members: [] } as never);
    const { result } = renderHook(() => useIncomingHandoffs(spaceId));
    await waitFor(() => expect(result.current.handoffs).toEqual([]));
    expect(api.directMessages).toHaveBeenCalledTimes(1);
    window.dispatchEvent(
      new CustomEvent("misty:space-message-event", { detail: { space_id: "elsewhere" } }),
    );
    window.dispatchEvent(new CustomEvent("misty:space-message-event", { detail: { spaceId } }));
    window.dispatchEvent(
      new CustomEvent("misty:space-conversation-event", { detail: { space_id: spaceId } }),
    );
    await waitFor(() => expect(api.directMessages).toHaveBeenCalledTimes(2), { timeout: 2_000 });
  });

  it("still shows the Space chat's handoffs when direct messages fail", async () => {
    api.directMessages.mockRejectedValue(new Error("offline"));
    api.members.mockResolvedValue({ members: [] } as never);
    const mentioned = message("", {
      content: [
        { type: "text", text: "Handoff: Ship it " },
        { type: "mention", user_id: "me", label: "Me" } as never,
      ],
    });
    stores.spaces.setState({ messagesBySpace: { [spaceId]: [mentioned] } });
    const { result } = renderHook(() => useIncomingHandoffs(spaceId));
    await waitFor(() => expect(result.current.handoffs).toHaveLength(1));
  });

  it("has none for someone signed out or reading a Space for reference only", () => {
    stores.user.setState({ me: undefined });
    expect(renderHook(() => useIncomingHandoffs(spaceId)).result.current.handoffs).toEqual([]);
    stores.user.setState({ me: { id: "me" } });
    stores.spaces.setState({ referenceOnly: true });
    expect(renderHook(() => useIncomingHandoffs(spaceId)).result.current.handoffs).toEqual([]);
    expect(api.directMessages).not.toHaveBeenCalled();
  });
});

function card(text: string, more: Partial<SpaceMessage> = {}, direct = true) {
  const sent = message(text, more);
  const onError = vi.fn();
  render(
    <TooltipProvider>
      <SpacePostCard
        message={sent}
        post={readSpacePost(sent)!}
        spaceId={spaceId}
        direct={direct}
        onError={onError}
      />
    </TooltipProvider>,
  );
  return { sent, onError };
}

describe("SpacePostCard", () => {
  it("shows what someone is working on", () => {
    card("Working on: the   login page");
    expect(screen.getByText("Working on")).toBeTruthy();
    expect(screen.getByText("the login page")).toBeTruthy();
  });

  it("shows a handoff meant for someone else without its actions", () => {
    card(handoffBody("Not mine"), {}, false);
    expect(screen.getByText("Not mine")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Dismiss" })).toBeNull();
  });

  it("gives a handoff to the person's only agent and marks it answered", async () => {
    stores.agents.setState({ agents: [{ id: "ag1", name: "Scout", enabled: true }] });
    vi.mocked(draftRequestForAgent).mockReturnValue(undefined as never);
    const { sent } = card(handoffBody("Check the login"));
    fireEvent.click(screen.getByRole("button", { name: "Give to my agent" }));
    expect(draftRequestForAgent).toHaveBeenCalledWith("ag1", "Check the login");
    expect(await screen.findByText("Answered")).toBeTruthy();
    const { result } = renderHook(() => useHandledHandoffs("me", spaceId));
    expect(result.current).toEqual([sent.id]);
  });

  it("says why an agent couldn't take it, and keeps it open", () => {
    stores.agents.setState({ agents: [{ id: "ag1", name: "Scout", enabled: true }] });
    vi.mocked(draftRequestForAgent).mockReturnValue("Scout is busy" as never);
    const { onError } = card(handoffBody("Check the login"));
    fireEvent.click(screen.getByRole("button", { name: "Give to my agent" }));
    expect(onError).toHaveBeenCalledWith("Scout is busy");
    expect(screen.queryByText("Answered")).toBeNull();
  });

  it("offers the agent it was asked for first among several", async () => {
    stores.agents.setState({
      agents: [
        { id: "ag1", name: "Scout", enabled: true },
        { id: "ag2", name: "Builder", enabled: true },
        { id: "ag3", name: "Off", enabled: false },
      ],
    });
    vi.mocked(draftRequestForAgent).mockReturnValue(undefined as never);
    card("", {
      content: [
        { type: "text", text: "Handoff: Build it" },
        { type: "mention", agent_id: "ag2", label: "Builder" } as never,
      ],
    });
    fireEvent.pointerDown(screen.getByRole("button", { name: "Give to my agent" }), {
      button: 0,
      pointerType: "mouse",
    });
    const items = await screen.findAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual(["Builder (asked for)", "Scout"]);
    fireEvent.click(items[0]!);
    expect(draftRequestForAgent).toHaveBeenCalledWith("ag2", expect.stringContaining("Build it"));
  });

  it("names the one agent asked for, and can't give it away with no agent", () => {
    stores.agents.setState({ agents: [{ id: "ag1", name: "Scout", enabled: true }] });
    card("", {
      content: [
        { type: "text", text: "Handoff: Scan it" },
        { type: "mention", agent_id: "ag1", label: "Scout" } as never,
      ],
    });
    expect(screen.getByRole("button", { name: "Give to Scout" })).toBeTruthy();
    cleanup();
    stores.agents.setState({ agents: [] });
    card(handoffBody("Nobody"));
    expect(screen.getByRole("button", { name: "Give to my agent" }).hasAttribute("disabled")).toBe(
      true,
    );
  });

  it("dismisses a handoff", async () => {
    card(handoffBody("Later"));
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(await screen.findByText("Answered")).toBeTruthy();
  });
});
