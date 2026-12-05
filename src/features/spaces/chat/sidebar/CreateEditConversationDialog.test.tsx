import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  SpaceChannelCategory,
  SpaceConversation,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";

const api = vi.hoisted(() => ({
  conversations: vi.fn(),
  roles: vi.fn(),
  createConversation: vi.fn(),
  updateConversation: vi.fn(),
  placeConversation: vi.fn(),
  setChannelOverwrites: vi.fn(),
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));

import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { CreateEditConversationDialog } from "./CreateEditConversationDialog";

const channel = (id: string, patch: Partial<SpaceConversation> = {}) =>
  ({
    id,
    kind: "channel",
    title: id,
    category_id: null,
    position: 0,
    created_at: "2026-01-01",
    updated_at: "2026-01-01",
    participants: [],
    overwrites: [],
    ...patch,
  }) as SpaceConversation;
const category = (id: string, name: string) =>
  ({ id, name, position: 0, created_at: "2026-01-01" }) as SpaceChannelCategory;
const role = (id: string, name: string, is_default = false) =>
  ({
    id,
    name,
    position: is_default ? 0 : 1,
    is_default,
    color: "",
    permissions: [],
  }) as unknown as SpaceRoleDef;

let n = 0;
let spaceId = "";

function show(props: Partial<Parameters<typeof CreateEditConversationDialog>[0]> = {}) {
  const onSaved = vi.fn();
  const onOpenChange = vi.fn();
  render(
    <CreateEditConversationDialog
      spaceId={spaceId}
      open
      onOpenChange={onOpenChange}
      onSaved={onSaved}
      {...props}
    />,
  );
  return { onSaved, onOpenChange };
}

const nameField = () => screen.getByRole("textbox");

beforeEach(() => {
  forgetSpaceResources();
  n += 1;
  spaceId = `space-${n}`;
  Object.values(api).forEach((mock) => mock.mockReset());
  ui.notify.mockReset();
  api.conversations.mockResolvedValue({
    conversations: [channel("general"), channel("design", { category_id: "work" })],
    categories: [category("work", "Work")],
  });
  api.roles.mockResolvedValue([]);
  useSpaceRolesStore.setState({ bySpace: {} });
});

afterEach(cleanup);

describe("making a channel", () => {
  it("creates a voice channel with the name typed, trimmed, in the category it was opened from", async () => {
    api.createConversation.mockResolvedValue(channel("new", { voice: true }));
    const { onSaved, onOpenChange } = show({ categoryId: "work" });
    expect(screen.getByRole("heading", { name: "New channel" })).toBeTruthy();
    const create = screen.getByRole("button", { name: "Create" });
    fireEvent.click(create);
    expect(await screen.findByText("Give the channel a name.")).toBeTruthy();
    expect(api.createConversation).not.toHaveBeenCalled();
    await screen.findByText("Category");
    fireEvent.click(screen.getByRole("radio", { name: "Voice" }));
    fireEvent.change(nameField(), { target: { value: "  hangout  " } });
    fireEvent.click(create);
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith(channel("new", { voice: true })));
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "hangout", {
      voice: true,
      categoryId: "work",
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(api.setChannelOverwrites).not.toHaveBeenCalled();
  });

  it("leaves a category it doesn't know out", async () => {
    api.createConversation.mockResolvedValue(channel("new"));
    show({ categoryId: "gone" });
    fireEvent.change(nameField(), { target: { value: "chat" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(api.createConversation).toHaveBeenCalledWith(spaceId, "chat", {
        voice: false,
        categoryId: null,
      }),
    );
  });

  it("makes a private channel only the picked roles can see", async () => {
    useSpaceRolesStore.setState({
      bySpace: {
        [spaceId]: [role("mods", "Mods"), role("crew", "Crew"), role("all", "@everyone", true)],
      },
    });
    api.createConversation.mockResolvedValue(channel("secret"));
    api.setChannelOverwrites.mockResolvedValue(channel("secret", { overwrites: [] }));
    const { onSaved } = show();
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(await screen.findByRole("checkbox", { name: /Mods/ }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Crew/ }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Crew/ }));
    fireEvent.change(nameField(), { target: { value: "secret" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(api.setChannelOverwrites).toHaveBeenCalledWith(spaceId, "secret", [
      { role_id: "all", allow: [], deny: ["messages.read"] },
      { role_id: "mods", allow: ["messages.read"], deny: [] },
    ]);
  });

  it("shows why it couldn't be saved and stays open", async () => {
    api.createConversation.mockRejectedValue(new Error("Name taken"));
    const { onSaved, onOpenChange } = show();
    fireEvent.change(nameField(), { target: { value: "dup" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith(
        expect.objectContaining({
          message: "Channel could not be saved. Name taken",
          tone: "error",
        }),
      ),
    );
    expect(onSaved).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });

  it("says so in plain words when the failure has no message", async () => {
    api.createConversation.mockRejectedValue("nope");
    show();
    fireEvent.change(nameField(), { target: { value: "dup" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith(
        expect.objectContaining({
          message: "Channel could not be saved. The channel could not be saved.",
        }),
      ),
    );
  });

  it("closes on Cancel", () => {
    const { onOpenChange } = show();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

describe("editing a channel", () => {
  it("renames it and keeps it where it is", async () => {
    const design = channel("design", { category_id: "work" });
    api.updateConversation.mockResolvedValue({ ...design, title: "Design" });
    const { onSaved } = show({ conversation: design });
    expect(screen.getByRole("heading", { name: "Edit channel" })).toBeTruthy();
    expect(screen.queryByRole("radio", { name: "Voice" })).toBeNull();
    await screen.findByText("Category");
    expect((nameField() as HTMLInputElement).value).toBe("design");
    fireEvent.change(nameField(), { target: { value: "Design" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith({ ...design, title: "Design" }));
    expect(api.updateConversation).toHaveBeenCalledWith(spaceId, "design", "Design");
    expect(api.placeConversation).not.toHaveBeenCalled();
  });

  it("moves a channel out of a category that is gone, to the end of the loose channels", async () => {
    const lost = channel("lost", { category_id: "gone" });
    api.updateConversation.mockResolvedValue(lost);
    api.placeConversation.mockResolvedValue({ ...lost, category_id: null });
    const { onSaved } = show({ conversation: lost });
    await screen.findByText("Category");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith({ ...lost, category_id: null }));
    expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "lost", null, "general");
  });

  it("opens a private channel back up to everyone", async () => {
    useSpaceRolesStore.setState({
      bySpace: { [spaceId]: [role("mods", "Mods"), role("all", "@everyone", true)] },
    });
    const hidden = channel("hidden", {
      overwrites: [
        { role_id: "all", allow: [], deny: ["messages.read"] },
        { role_id: "mods", allow: ["messages.read"], deny: [] },
      ],
    });
    api.updateConversation.mockResolvedValue(hidden);
    api.setChannelOverwrites.mockResolvedValue({ ...hidden, overwrites: [] });
    const { onSaved } = show({ conversation: hidden });
    const toggle = screen.getByRole("switch");
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("checkbox", { name: /Mods/ }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(toggle);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith({ ...hidden, overwrites: [] }));
    expect(api.setChannelOverwrites).toHaveBeenCalledWith(spaceId, "hidden", []);
  });
});
