import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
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
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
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
    kind: "channel",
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

function show(conversation: SpaceConversation | undefined, space: Partial<Space> = {}) {
  useSpacesStore.setState({
    spaces: [{ id: spaceId, role: "owner", ...space } as Space],
    referenceOnly: false,
  } as never);
  const onDeleted = vi.fn();
  render(
    <>
      <Listing />
      <ChannelRowMenu spaceId={spaceId} conversation={conversation} onDeleted={onDeleted}>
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
  forgetSpaceResources();
  n += 1;
  spaceId = `space-${n}`;
  Object.values(api).forEach((mock) => mock.mockReset());
  ui.notify.mockReset();
  useSpaceRolesStore.setState({ bySpace: {} });
  useMessageNotices.setState({
    value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: [] },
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

describe("a channel's right-click menu", () => {
  it("offers inviting, muting and the owner's tools", async () => {
    show(channel("random", { position: 1 }));
    await openMenu();
    expect(screen.getByRole("menuitem", { name: "Invite people" })).toBeTruthy();
    expect(screen.getByRole("menuitemcheckbox", { name: "Mute channel" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Edit channel" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Move up" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Move down" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Delete channel" })).toBeTruthy();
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

  it("moves a channel down past the next one and shows the saved place", async () => {
    api.placeConversation.mockResolvedValue(channel("random", { position: 2 }));
    show(channel("random", { position: 1 }));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Move down" }));
    await waitFor(() =>
      expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "random", null, "news"),
    );
    await waitFor(() => expect(api.conversations).toHaveBeenCalledTimes(2));
  });

  it("moves a channel in a category up to its top", async () => {
    api.placeConversation.mockResolvedValue(channel("art", { category_id: "work" }));
    show(channel("art", { category_id: "work", position: 1 }));
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Move down" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: "Move up" }));
    await waitFor(() =>
      expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "art", "work", null),
    );
  });

  it("says so when the channel couldn't be moved", async () => {
    api.placeConversation.mockRejectedValue(new Error("down"));
    show(channel("general"));
    await openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Move down" }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The channel couldn't be moved. Try again.",
        tone: "error",
      }),
    );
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
      value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: [spaceId] },
    });
    show(channel("general"), { role: "member", permissions: [] });
    await openMenu();
    const item = screen.getByRole("menuitemcheckbox", { name: /Mute channel/ });
    expect(item.getAttribute("aria-checked")).toBe("true");
    expect(item.getAttribute("aria-disabled")).toBe("true");
  });

  it("leaves a voice channel plain for someone who can do nothing with it", async () => {
    show(channel("lounge", { voice: true }), { role: "member", permissions: [] });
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
});
