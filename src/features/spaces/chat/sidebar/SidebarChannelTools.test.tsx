import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Space,
  SpaceChannelCategory,
  SpaceConversation,
} from "@/features/spaces/api/dto/entities";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";

const api = vi.hoisted(() => ({
  conversations: vi.fn(),
  roles: vi.fn(),
  placeConversation: vi.fn(),
  deleteOrClearConversation: vi.fn(),
  updateConversation: vi.fn(),
  renameGeneralChannel: vi.fn(),
  hideConversation: vi.fn(),
  shareWithSpace: vi.fn(),
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));
const agentList = vi.hoisted(() => vi.fn());

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@/features/agents", () => ({
  ChannelHostingSection: () => null,
  mistyEngine: "misty",
  openAgentsHub: vi.fn(),
  saveAgent: vi.fn(),
  spaceAgentsAPI: { list: agentList },
  useEnginesList: () => ({ data: [], loading: false }),
}));
vi.mock("@/features/spaces/components/space-row/SpaceDialogs", () => ({
  SpaceDialogs: (props: { open: string | null }) =>
    props.open ? <div role="dialog" aria-label={`Space dialog ${props.open}`} /> : null,
}));

import { Button } from "@misty/ui";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { useSpaceConversations } from "./use_space_conversations";
import { ChannelRowMenu } from "./SidebarChannelTools";

const channel = (id: string, patch: Partial<SpaceConversation> = {}) =>
  ({
    id,
    kind: "text",
    title: id,
    category_id: null,
    created_at: "2026-01-01",
    updated_at: "2026-01-01",
    participants: [],
    ...patch,
  }) as SpaceConversation;
const category = (id: string) =>
  ({ id, name: id, position: 0, created_at: "2026-01-01" }) as SpaceChannelCategory;

let n = 0;
let spaceId = "";

function Listing() {
  const { conversations } = useSpaceConversations(spaceId);
  return (
    <ul aria-label="Channels">
      {conversations.map((item) => (
        <li key={item.id}>{item.title}</li>
      ))}
    </ul>
  );
}

function show(
  conversation: SpaceConversation | undefined,
  space: Partial<Space> = {},
  onNewThread?: () => void,
) {
  useSpacesStore.setState({
    spaces: [{ id: spaceId, role: "owner", ...space } as Space],
    referenceOnly: false,
  } as never);
  const onDeleted = vi.fn();
  render(
    <>
      <Listing />
      <ChannelRowMenu
        spaceId={spaceId}
        conversation={conversation}
        onDeleted={onDeleted}
        threadAction={onNewThread && <Button onClick={onNewThread}>New thread</Button>}
      >
        <Button>Row</Button>
      </ChannelRowMenu>
    </>,
  );
  return { onDeleted };
}

async function openMenu() {
  await screen.findByText("general");
  fireEvent.contextMenu(screen.getByRole("button", { name: "Row" }));
  return screen.findByRole("menu");
}

beforeEach(() => {
  agentList.mockReset();
  agentList.mockResolvedValue({ agents: [] });
  forgetSpaceResources();
  n += 1;
  spaceId = `space-${n}`;
  Object.values(api).forEach((mock) => mock.mockReset());
  ui.notify.mockReset();
  useSpaceRolesStore.setState({ bySpace: {} });
  useMessageNotices.setState({
    value: { spaces: "mentions", sound: true, badge: true, muted: [] },
  });
  api.roles.mockResolvedValue([]);
  api.conversations.mockResolvedValue({
    conversations: [
      channel("general", { position: 0 }),
      channel("random", { position: 1 }),
      channel("news", { position: 2 }),
      channel("design", { category_id: "work", position: 0 }),
      channel("art", { category_id: "work", position: 1 }),
    ],
    categories: [category("work")],
  });
});

afterEach(cleanup);

describe("channel actions", () => {
  it("offers inviting, muting and the owner's tools, leaving moving to dragging", async () => {
    show(channel("random", { position: 1 }));
    await openMenu();
    expect(screen.getByRole("menuitem", { name: "Invite people" })).toBeTruthy();
    expect(screen.getByRole("menuitemcheckbox", { name: "Mute channel" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Edit channel" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Move up" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Move down" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Delete channel" })).toBeTruthy();
  });

  it.each(["general", "main"])("renames %s without exposing deletion", async (name) => {
    const main = channel("main", { kind: "agent", is_orchestrator: true });
    api.renameGeneralChannel.mockResolvedValue({ general_channel_name: "Lobby" });
    api.updateConversation.mockResolvedValue(channel("main", { title: "Lobby" }));
    const create = vi.fn();
    show(name === "main" ? main : undefined, {}, create);
    await screen.findByText("general");
    const row = screen.getByRole("button", { name: "Row" });
    fireEvent.pointerOver(row, { pointerType: "mouse" });
    expect(row.parentElement?.hasAttribute("data-touch-hover")).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "New thread" }));
    expect(create).toHaveBeenCalledOnce();
    fireEvent.pointerDown(screen.getByRole("button", { name: "Channel actions" }), {
      button: 0,
      pointerType: "mouse",
      ctrlKey: false,
    });
    const rename = await screen.findByRole("menuitem", { name: "Rename channel" });
    expect(rename.querySelector(".lucide-pencil")).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Delete channel" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: "Rename channel" }));
    const input = await screen.findByRole("textbox");
    expect((input as HTMLInputElement).value).toBe(name);
    fireEvent.change(input, { target: { value: "Lobby" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
    if (name === "main") {
      expect(api.updateConversation).toHaveBeenCalledWith(spaceId, "main", "Lobby");
      expect(screen.getByText("Lobby")).toBeTruthy();
    } else {
      expect(api.renameGeneralChannel).toHaveBeenCalledWith(spaceId, "Lobby");
      expect(useSpacesStore.getState().spaces[0]?.general_channel_name).toBe("Lobby");
    }
  });

  it("keeps default channel names read-only for members without management rights", async () => {
    show(undefined, { role: "member", permissions: ["messages.read"] });
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Rename channel" })).toBeNull();
  });

  it("opens the invite dialog", async () => {
    show(channel("general"));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Invite people" }));
    expect(await screen.findByRole("dialog", { name: "Space dialog invite" })).toBeTruthy();
  });

  it("mutes the channel", async () => {
    show(channel("general"));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitemcheckbox", { name: "Mute channel" }));
    expect(useMessageNotices.getState().value.muted).toContain(`${spaceId}/general`);
  });

  it("deletes the channel after asking, and drops it from the list", async () => {
    api.deleteOrClearConversation.mockResolvedValue(undefined);
    const { onDeleted } = show(channel("news", { position: 2 }));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete channel" }));
    expect(await screen.findByText("#news and its messages, for everyone.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(onDeleted).toHaveBeenCalled());
    expect(api.deleteOrClearConversation).toHaveBeenCalledWith(spaceId, "news");
    expect(screen.queryByText("news")).toBeNull();
  });

  it("says so when the channel couldn't be deleted", async () => {
    api.deleteOrClearConversation.mockRejectedValue(new Error("no"));
    const { onDeleted } = show(channel("news", { position: 2 }));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete channel" }));
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The channel couldn't be deleted. Try again.",
        tone: "error",
      }),
    );
    expect(onDeleted).not.toHaveBeenCalled();
  });

  it("edits the channel and shows the new name", async () => {
    api.updateConversation.mockResolvedValue(channel("general", { title: "lobby" }));
    show(channel("general"));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Edit channel" }));
    const field = await screen.findByRole("textbox");
    fireEvent.change(field, { target: { value: "lobby" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("lobby")).toBeTruthy();
  });

  it("shows a member only muting", async () => {
    show(channel("general"), { role: "member", permissions: ["messages.read"] });
    await openMenu();
    expect(screen.getByRole("menuitemcheckbox", { name: "Mute channel" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Invite people" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Edit channel" })).toBeNull();
  });

  it("can't mute one channel while the whole Space is muted", async () => {
    useMessageNotices.setState({
      value: { spaces: "mentions", sound: true, badge: true, muted: [spaceId] },
    });
    show(channel("general"), { role: "member", permissions: [] });
    await openMenu();
    const item = screen.getByRole("menuitemcheckbox", { name: /Mute channel/ });
    expect(item.getAttribute("aria-checked")).toBe("true");
    expect(item.getAttribute("aria-disabled")).toBe("true");
  });

  it("opens voice channel actions from the hover button without joining the call", async () => {
    show(channel("lounge", { kind: "voice" }));
    await screen.findByText("general");
    fireEvent.pointerOver(screen.getByRole("button", { name: "Row" }), { pointerType: "mouse" });
    fireEvent.pointerDown(screen.getByRole("button", { name: "Channel actions" }), {
      button: 0,
      pointerType: "mouse",
      ctrlKey: false,
    });
    expect(await screen.findByRole("menuitem", { name: "Edit channel" })).toBeTruthy();
    expect(screen.queryByRole("menuitemcheckbox", { name: "Mute channel" })).toBeNull();
  });

  it("leaves a voice channel plain for someone who can do nothing with it", async () => {
    show(channel("lounge", { kind: "voice" }), { role: "member", permissions: [] });
    await screen.findByText("general");
    fireEvent.contextMenu(screen.getByRole("button", { name: "Row" }));
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("keeps working in reference mode with no edit tools", async () => {
    show(channel("general"));
    useSpacesStore.setState({ referenceOnly: true } as never);
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Invite people" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Delete channel" })).toBeNull();
  });

  it("closes a direct chat for the person, with nothing to edit", async () => {
    api.hideConversation.mockResolvedValue(undefined);
    const ana = channel("ana", {
      audience: "direct",
      participants: [
        { kind: "person", user_id: "me", name: "Me", joined_at: "" },
        { kind: "person", user_id: "ana", name: "Ana", joined_at: "" },
      ],
    });
    const { onDeleted } = show(ana, { role: "member", permissions: ["messages.read"] });
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Edit channel" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Delete chat" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: "Close chat" }));
    await waitFor(() => expect(onDeleted).toHaveBeenCalled());
    expect(api.hideConversation).toHaveBeenCalledWith(spaceId, "ana");
  });

  it("lets the one who stayed delete a direct chat the other person left", async () => {
    api.deleteOrClearConversation.mockResolvedValue(undefined);
    const left = channel("left", {
      audience: "direct",
      left_at: "2026-01-02",
      left_name: "ana",
      participants: [{ kind: "person", user_id: "me", name: "Me", joined_at: "" }],
    });
    show(left, { role: "member", permissions: ["messages.read"] });
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete chat" }));
    expect(await screen.findByText("Your chat with ana and its messages.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(api.deleteOrClearConversation).toHaveBeenCalledWith(spaceId, "left"),
    );
  });

  it("shares a single agent channel with the Space after asking, open to everyone by default", async () => {
    const mine = channel("mine", {
      kind: "agent",
      audience: "single",
      agent_id: "scout",
      permissions: ["messages.read", "channels.manage"],
    });
    api.shareWithSpace.mockResolvedValue({ ...mine, audience: "space" });
    show(mine);
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Channel access" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: "Share with the Space" }));
    expect(
      await screen.findByRole("heading", { name: "Share this channel with the Space?" }),
    ).toBeTruthy();
    await waitFor(() =>
      expect(screen.getByRole<HTMLButtonElement>("button", { name: "Share" }).disabled).toBe(false),
    );
    fireEvent.click(screen.getByRole("button", { name: "Share" }));
    await waitFor(() =>
      expect(api.shareWithSpace).toHaveBeenCalledWith(spaceId, "mine", undefined),
    );
  });

  it("sends the access picked in the share dialog with the share, keeping its maker in", async () => {
    useSpaceRolesStore.setState((state) => ({
      bySpace: {
        ...state.bySpace,
        [spaceId]: [
          { id: "everyone", name: "@everyone", is_default: true, permissions: [] },
          { id: "crew", name: "Crew", is_default: false, permissions: [] },
        ] as never,
      },
    }));
    useSpacesStore.setState((state) => ({
      membersBySpace: { ...state.membersBySpace, [spaceId]: [] },
    }));
    const mine = channel("mine", {
      kind: "agent",
      audience: "single",
      agent_id: "scout",
      permissions: ["messages.read", "channels.manage"],
    });
    api.shareWithSpace.mockResolvedValue({ ...mine, audience: "space" });
    show(mine);
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Share with the Space" }));
    await screen.findByRole("heading", { name: "Share this channel with the Space?" });
    const everyone = await screen.findByRole("radiogroup", {
      name: "See the channel, for Everyone",
    });
    fireEvent.click(within(everyone).getByRole("radio", { name: /deny/i }));
    const crew = screen.getByRole("radiogroup", { name: "See the channel, for Crew" });
    fireEvent.click(within(crew).getByRole("radio", { name: /allow/i }));
    fireEvent.click(screen.getByRole("button", { name: "Share" }));
    await waitFor(() =>
      expect(api.shareWithSpace).toHaveBeenCalledWith(spaceId, "mine", [
        { role_id: "everyone", allow: [], deny: ["messages.read"] },
        { role_id: "crew", allow: ["messages.read"], deny: [] },
        { user_id: "me", allow: ["messages.read"], deny: [] },
      ]),
    );
  });

  it("says a private agent becomes visible when its single channel is shared", async () => {
    agentList.mockResolvedValue({
      agents: [{ agent_id: "scout", agent_name: "Scout", visibility: "private" }],
    });
    const mine = channel("mine", {
      kind: "agent",
      audience: "single",
      agent_id: "scout",
      title: "Scout",
      permissions: ["messages.read", "channels.manage"],
    });
    show(mine);
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Share with the Space" }));
    expect(
      await screen.findByText(
        "Everyone who can see Scout will read its whole history, every thread. Scout becomes visible to everyone in the Space. This can't be undone.",
      ),
    ).toBeTruthy();
  });

  it("deletes a single agent channel as its maker's own", async () => {
    const mine = channel("mine", {
      kind: "agent",
      audience: "single",
      title: "Scout",
      permissions: ["messages.read", "channels.manage"],
    });
    show(mine, { role: "member", permissions: ["messages.read", "channels.create_single"] });
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete channel" }));
    expect(await screen.findByText("Scout and its messages.")).toBeTruthy();
  });

  it("offers sharing a single channel only to a maker who may manage channels", async () => {
    const mine = channel("mine", {
      kind: "agent",
      audience: "single",
      agent_id: "scout",
      permissions: ["messages.read", "channels.manage"],
    });
    show(mine, { role: "member", permissions: ["messages.read", "channels.create_single"] });
    await openMenu();
    expect(screen.getByRole("menuitem", { name: "Edit channel" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Share with the Space" })).toBeNull();
  });
  it("offers no sharing for a single channel whose agent was removed", async () => {
    const orphan = channel("orphan", {
      kind: "agent",
      audience: "single",
      agent_id: null,
      agent_unavailable: "removed",
      permissions: ["messages.read", "channels.manage"],
    });
    show(orphan);
    await openMenu();
    expect(screen.getByRole("menuitem", { name: "Delete channel" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Share with the Space" })).toBeNull();
  });

  it("offers no sharing for a single channel whose agent went private", async () => {
    const hidden = channel("hidden", {
      kind: "agent",
      audience: "single",
      agent_id: "scout",
      agent_unavailable: "private",
      permissions: ["messages.read", "channels.manage"],
    });
    show(hidden);
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Share with the Space" })).toBeNull();
  });

  it("waits for the roles before sharing, and says when they couldn't load", async () => {
    const pending: ((error: Error) => void)[] = [];
    api.roles.mockImplementation(
      () => new Promise((_, reject: (error: Error) => void) => pending.push(reject)),
    );
    useSpacesStore.setState((state) => ({
      membersBySpace: { ...state.membersBySpace, [spaceId]: [] },
    }));
    const mine = channel("mine", {
      kind: "agent",
      audience: "single",
      agent_id: "scout",
      permissions: ["messages.read", "channels.manage"],
    });
    show(mine);
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Share with the Space" }));
    await screen.findByRole("heading", { name: "Share this channel with the Space?" });
    expect(screen.getByRole("status", { name: "Loading the channel's access" })).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Share" }).disabled).toBe(true);
    api.roles.mockResolvedValue([
      { id: "everyone", name: "@everyone", is_default: true, permissions: [], position: 0 },
    ]);
    pending.forEach((reject) => reject(new Error("The server is down")));
    expect(await screen.findByText("The channel's access couldn't load")).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Share" }).disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(
      await screen.findByRole("radiogroup", { name: "See the channel, for Everyone" }),
    ).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Share" }).disabled).toBe(false);
    expect(api.shareWithSpace).not.toHaveBeenCalled();
  });
});
