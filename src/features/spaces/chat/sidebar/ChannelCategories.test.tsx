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
  createConversation: vi.fn(),
  createCategory: vi.fn(),
  updateCategory: vi.fn(),
  deleteCategory: vi.fn(),
  placeConversation: vi.fn(),
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));

import { Button } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { ChannelCategoryList, ChannelHeadingTools, ChannelList } from "./ChannelCategories";
import { channelLayout } from "./channel_layout";
import { useCollapsedCategories } from "./collapsed_categories";
import { NewChannelButton } from "./NewChannelButton";
import { useSpaceConversations } from "./use_space_conversations";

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
const category = (id: string, name: string, position: number) =>
  ({ id, name, position, created_at: "2026-01-01" }) as SpaceChannelCategory;

let n = 0;
let spaceId = "";

function setSpace(space: Partial<Space> = {}, referenceOnly = false) {
  useSpacesStore.setState({
    spaces: [{ id: spaceId, role: "owner", ...space } as Space],
    referenceOnly,
  } as never);
}

const row = (conversation: SpaceConversation) => (
  <Button key={conversation.id}>{conversation.title}</Button>
);

function Sidebar(props: {
  onCreated(conversation: SpaceConversation): void;
  keepShown?: string[];
}) {
  const { conversations, categories } = useSpaceConversations(spaceId);
  const layout = channelLayout(conversations, categories);
  return (
    <>
      <ChannelHeadingTools spaceId={spaceId} categories={categories} onCreated={props.onCreated} />
      <ChannelList spaceId={spaceId} categoryId={null} channels={layout.loose} row={row} />
      <ChannelCategoryList
        spaceId={spaceId}
        layout={layout}
        keepShown={props.keepShown ?? []}
        slots={(group) =>
          group.id === "work" && props.keepShown?.includes("everyone")
            ? { before: <Button>Everyone</Button>, keepBefore: true }
            : {}
        }
        row={row}
        onCreated={props.onCreated}
      />
    </>
  );
}

async function show(keepShown?: string[]) {
  const onCreated = vi.fn();
  render(<Sidebar onCreated={onCreated} keepShown={keepShown} />);
  await screen.findByText("general");
  return { onCreated };
}

const section = (name: string) => screen.getByRole("region", { name });

async function openMenu(label: string, within_: HTMLElement = document.body) {
  fireEvent.pointerDown(within(within_).getByRole("button", { name: label }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
  return screen.findByRole("menu");
}

beforeEach(() => {
  forgetSpaceResources();
  n += 1;
  spaceId = `space-${n}`;
  Object.values(api).forEach((mock) => mock.mockReset());
  ui.notify.mockReset();
  useSpaceRolesStore.setState({ bySpace: {} });
  useCollapsedCategories.setState({ value: [] });
  api.roles.mockResolvedValue([]);
  api.conversations.mockResolvedValue({
    conversations: [
      channel("general", { position: 0 }),
      channel("random", { position: 1 }),
      channel("design", { category_id: "work", position: 0 }),
      channel("art", { category_id: "work", position: 1 }),
      channel("songs", { category_id: "fun", position: 0 }),
    ],
    categories: [
      category("work", "Work", 0),
      category("fun", "Fun", 1),
      category("empty", "Empty", 2),
    ],
  });
  setSpace();
});

afterEach(cleanup);

describe("channel categories in the sidebar", () => {
  it("reveals the heading tools on pointer entry even without CSS hover support", async () => {
    await show();
    const category = within(section("Work"));
    const toggle = category.getByRole("button", { name: "Work" });
    const heading = toggle.closest('[data-slot="nav-group-heading"]')!;
    const tools = heading.querySelector('[data-slot="row-tools"]');
    expect(heading.querySelector('[data-slot="row-tools-cover"]')).toBeNull();
    expect(tools).toBeTruthy();
    for (const action of ["Create channel", "Category actions"])
      expect(tools?.contains(category.getByRole("button", { name: action }))).toBe(true);
    fireEvent.pointerOver(toggle, { pointerType: "mouse" });
    expect(heading.hasAttribute("data-touch-hover")).toBe(true);
    fireEvent.pointerOut(heading, { pointerType: "mouse" });
    expect(heading.hasAttribute("data-touch-hover")).toBe(false);
  });

  it("shows each category with its channels, and folds one away keeping the open channel", async () => {
    await show(["art"]);
    expect(within(section("Work")).getByRole("button", { name: "design" })).toBeTruthy();
    fireEvent.click(within(section("Work")).getByRole("button", { name: "Work", expanded: true }));
    expect(within(section("Work")).queryByRole("button", { name: "design" })).toBeNull();
    expect(within(section("Work")).getByRole("button", { name: "art" })).toBeTruthy();
    expect(useCollapsedCategories.getState().value).toEqual(["work"]);
  });

  it("keeps the selected general channel visible when folding its category", async () => {
    await show(["everyone"]);
    fireEvent.click(within(section("Work")).getByRole("button", { name: "Work", expanded: true }));
    expect(within(section("Work")).getByRole("button", { name: "Everyone" })).toBeTruthy();
    expect(within(section("Work")).queryByRole("button", { name: "design" })).toBeNull();
  });

  it("hides an empty category and every tool from a member who can't manage channels", async () => {
    setSpace({ role: "member", permissions: ["messages.read"] });
    await show();
    expect(screen.queryByRole("region", { name: "Empty" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Create channel" })).toBeNull();
    expect(screen.getByRole("region", { name: "Fun" })).toBeTruthy();
  });

  it("lets a member who may start direct chats create from a heading, with no category tools", async () => {
    setSpace({ role: "member", permissions: ["messages.read", "direct.start"] });
    await show();
    expect(within(section("Fun")).getByRole("button", { name: "Create channel" })).toBeTruthy();
    expect(within(section("Fun")).queryByRole("button", { name: "Create" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Category actions" })).toBeNull();
  });

  it("creates a channel in a category from its heading", async () => {
    api.createConversation.mockResolvedValue(channel("ideas", { category_id: "fun" }));
    const { onCreated } = await show();
    fireEvent.click(within(section("Fun")).getByRole("button", { name: "Create channel" }));
    fireEvent.change(await screen.findByRole("textbox"), { target: { value: "ideas" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(onCreated).toHaveBeenCalledWith(expect.objectContaining({ id: "ideas" })),
    );
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "ideas", {
      kind: "text",
      categoryId: "fun",
    });
  });

  it("creates a category from the channels' own menu", async () => {
    api.createCategory.mockResolvedValue(category("new", "Later", 3));
    await show();
    await openMenu("Channel actions");
    fireEvent.click(screen.getByRole("menuitem", { name: "Create category" }));
    fireEvent.change(await screen.findByRole("textbox"), { target: { value: "Later" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByRole("region", { name: "Later" })).toBeTruthy();
    expect(api.createCategory).toHaveBeenCalledWith(spaceId, "Later");
  });

  it("opens the channel dialog from the channels' own plus, and lists it in no menu", async () => {
    await show();
    await openMenu("Category actions", section("Fun"));
    expect(screen.queryByRole("menuitem", { name: "Create channel" })).toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    fireEvent.click(screen.getAllByRole("button", { name: "Create channel" })[0]!);
    expect(await screen.findByRole("heading", { name: "New channel" })).toBeTruthy();
  });

  it("renames the default category while keeping it protected from deletion", async () => {
    const initial = { ...category("default", "Channels", 0), default: true };
    api.conversations.mockResolvedValue({
      conversations: [channel("general")],
      categories: [initial],
    });
    api.updateCategory.mockResolvedValue({ ...initial, name: "Team" });
    await show();
    await openMenu("Category actions", section("Channels"));
    expect(screen.queryByRole("menuitem", { name: "Delete category" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: "Rename category" }));
    fireEvent.change(await screen.findByRole("textbox"), { target: { value: "Team" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("region", { name: "Team" })).toBeTruthy();
    expect(api.updateCategory).toHaveBeenCalledWith(spaceId, "default", { name: "Team" });
  });

  it("renames a category", async () => {
    api.updateCategory.mockResolvedValue(category("fun", "Play", 1));
    await show();
    await openMenu("Category actions", section("Fun"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Rename category" }));
    const field = await screen.findByRole("textbox");
    expect((field as HTMLInputElement).value).toBe("Fun");
    fireEvent.change(field, { target: { value: "Play" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("region", { name: "Play" })).toBeTruthy();
    expect(api.updateCategory).toHaveBeenCalledWith(spaceId, "fun", { name: "Play" });
  });

  it("leaves moving a category to dragging, not its menu", async () => {
    await show();
    await openMenu("Category actions", section("Fun"));
    expect(screen.queryByRole("menuitem", { name: "Move up" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Move down" })).toBeNull();
  });

  it("deletes a category after asking, moving its channels out of it", async () => {
    api.deleteCategory.mockResolvedValue(undefined);
    await show();
    await openMenu("Category actions", section("Fun"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete category" }));
    expect(await screen.findByText('Delete "Fun"?')).toBeTruthy();
    api.conversations.mockResolvedValue({
      conversations: [channel("general"), channel("songs", { position: 5 })],
      categories: [],
    });
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Fun" })).toBeNull());
    expect(api.deleteCategory).toHaveBeenCalledWith(spaceId, "fun");
    expect(screen.getByRole("button", { name: "songs" })).toBeTruthy();
  });

  it("moves a channel with the keyboard, saving its new place", async () => {
    api.placeConversation.mockResolvedValue(channel("design"));
    await show();
    fireEvent.keyDown(within(section("Work")).getByRole("button", { name: "design" }), {
      key: "ArrowDown",
      altKey: true,
      shiftKey: true,
    });
    await waitFor(() =>
      expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "design", "work", "art"),
    );
  });

  it("moves a category with the keyboard", async () => {
    api.updateCategory.mockResolvedValue(category("work", "Work", 1));
    await show();
    fireEvent.keyDown(
      within(section("Work")).getByRole("button", { name: "Work", expanded: true }),
      {
        key: "ArrowDown",
        altKey: true,
        shiftKey: true,
      },
    );
    await waitFor(() =>
      expect(api.updateCategory).toHaveBeenCalledWith(spaceId, "work", { afterId: "fun" }),
    );
  });

  it("ignores a keyboard move past the end", async () => {
    await show();
    fireEvent.keyDown(screen.getByRole("button", { name: "random" }), {
      key: "ArrowDown",
      altKey: true,
      shiftKey: true,
    });
    expect(api.placeConversation).not.toHaveBeenCalled();
  });

  it("draws nothing for a Space without categories", async () => {
    api.conversations.mockResolvedValue({ conversations: [channel("general")], categories: [] });
    await show();
    expect(screen.queryByRole("region")).toBeNull();
  });
});

describe("the new channel button", () => {
  it("creates a channel for someone who may manage channels", async () => {
    api.createConversation.mockResolvedValue(channel("fresh"));
    const onCreated = vi.fn();
    render(<NewChannelButton spaceId={spaceId} onCreated={onCreated} />);
    fireEvent.click(screen.getByRole("button", { name: "Create channel" }));
    fireEvent.change(await screen.findByRole("textbox"), { target: { value: "fresh" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith(channel("fresh")));
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "fresh", {
      kind: "text",
      categoryId: null,
    });
  });

  it("isn't there for a member, nor in reference mode", () => {
    setSpace({ role: "member", permissions: ["channels.manage"] }, true);
    render(<NewChannelButton spaceId={spaceId} onCreated={() => undefined} />);
    expect(screen.queryByRole("button", { name: "Create channel" })).toBeNull();
    cleanup();
    setSpace({ role: "member", permissions: [] });
    render(<NewChannelButton spaceId={spaceId} onCreated={() => undefined} />);
    expect(screen.queryByRole("button", { name: "Create channel" })).toBeNull();
  });

  it("is there for a member given channel management", () => {
    setSpace({ role: "member", permissions: ["channels.manage"] });
    render(<NewChannelButton spaceId={spaceId} onCreated={() => undefined} />);
    expect(screen.getByRole("button", { name: "Create channel" })).toBeTruthy();
  });
});
