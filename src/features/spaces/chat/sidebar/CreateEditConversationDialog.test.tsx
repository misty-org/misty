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
const auth = vi.hoisted(() => ({ id: undefined as string | undefined }));
const agents = vi.hoisted(() => ({
  engines: [] as { id: string; name: string; installed: boolean }[],
  save: vi.fn(),
  remove: vi.fn(),
  list: vi.fn(),
  openHub: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: auth.id ? { id: auth.id } : null }),
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
vi.mock("@/features/agents", () => ({
  mistyEngine: "misty",
  openAgentsHub: agents.openHub,
  saveAgent: agents.save,
  removeAgent: agents.remove,
  spaceAgentsAPI: { list: agents.list },
  useEnginesList: () => ({ data: agents.engines, loading: false }),
}));

import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { CreateEditConversationDialog } from "./CreateEditConversationDialog";

const channel = (id: string, patch: Partial<SpaceConversation> = {}) =>
  ({
    id,
    kind: "text",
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
  Element.prototype.scrollIntoView ??= () => undefined;
  auth.id = undefined;
  forgetSpaceResources();
  n += 1;
  spaceId = `space-${n}`;
  Object.values(api).forEach((mock) => mock.mockReset());
  agents.engines = [
    { id: "claude", name: "Claude Code", installed: true },
    { id: "codex", name: "Codex", installed: false },
  ];
  agents.save.mockReset();
  agents.remove.mockReset();
  agents.remove.mockResolvedValue(undefined);
  agents.list.mockReset();
  agents.list.mockResolvedValue({ agents: [] });
  agents.openHub.mockReset();
  ui.notify.mockReset();
  api.conversations.mockResolvedValue({
    conversations: [channel("general"), channel("design", { category_id: "work" })],
    categories: [category("work", "Work")],
  });
  api.roles.mockResolvedValue([]);
  useSpaceRolesStore.setState({ bySpace: {} });
  useSpacesStore.setState({
    spaces: [{ id: spaceId, role: "owner" }] as never,
    referenceOnly: false,
    membersBySpace: {
      [spaceId]: [
        { user_id: "me", name: "Me" },
        { user_id: "ana", name: "Ana" },
      ] as never,
    },
  });
});

afterEach(cleanup);

describe("making a channel", () => {
  it("creates a voice channel with the name typed, trimmed, in the category it was opened from", async () => {
    api.createConversation.mockResolvedValue(channel("new", { kind: "voice" }));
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
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith(channel("new", { kind: "voice" })));
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "hangout", {
      kind: "voice",
      categoryId: "work",
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(api.setChannelOverwrites).not.toHaveBeenCalled();
  });

  it("makes an agent channel with a new agent on the first installed engine", async () => {
    agents.save.mockResolvedValue({ id: "scout", revision: 1 });
    api.createConversation.mockResolvedValue(channel("scout-room", { kind: "agent" }));
    const { onSaved } = show();
    fireEvent.click(screen.getByRole("radio", { name: "Agent" }));
    expect(
      (await screen.findByRole("radio", { name: /Claude Code/ })).getAttribute("aria-checked"),
    ).toBe("true");
    fireEvent.change(nameField(), { target: { value: "Scout" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(agents.save).toHaveBeenCalledWith(
      expect.objectContaining({ name: "Scout", engine: "claude", enabled: true }),
      undefined,
      { spaceId },
    );
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "Scout", {
      kind: "agent",
      agentId: "scout",
      categoryId: null,
    });
  });

  it("says the agent didn't reach the Space and makes no channel when it isn't published", async () => {
    agents.save.mockResolvedValue({ id: "personal_local", revision: 0 });
    const { onSaved } = show();
    fireEvent.click(screen.getByRole("radio", { name: "Agent" }));
    await screen.findByRole("radio", { name: /Claude Code/ });
    fireEvent.change(nameField(), { target: { value: "Scout" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith(
        expect.objectContaining({
          message:
            "Channel could not be saved. The agent couldn't reach the Space. Try again once you're online.",
        }),
      ),
    );
    expect(agents.remove).toHaveBeenCalledWith("personal_local");
    expect(api.createConversation).not.toHaveBeenCalled();
    expect(onSaved).not.toHaveBeenCalled();
  });

  it("sets no access on a direct chat after access was changed for a group", async () => {
    auth.id = "me";
    useSpaceRolesStore.setState({
      bySpace: { [spaceId]: [role("mods", "Mods"), role("all", "@everyone", true)] },
    });
    api.createConversation.mockResolvedValue(channel("d", { audience: "direct" }));
    const { onSaved } = show();
    fireEvent.click(await screen.findByRole("checkbox", { name: /Mods/ }));
    fireEvent.click(screen.getByRole("radio", { name: "Direct" }));
    fireEvent.click(screen.getByRole("button", { name: "Person" }));
    fireEvent.click(await screen.findByRole("option", { name: "Ana" }));
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(api.setChannelOverwrites).not.toHaveBeenCalled();
  });

  it("sends the person to install an engine when none is installed", async () => {
    agents.engines = [{ id: "codex", name: "Codex", installed: false }];
    const { onOpenChange } = show();
    fireEvent.click(screen.getByRole("radio", { name: "Agent" }));
    fireEvent.click(await screen.findByText("Install an engine"));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(agents.openHub).toHaveBeenCalledWith("clis");
  });

  it("makes a single agent channel with an agent already in the Space, and no access to set", async () => {
    agents.list.mockResolvedValue({
      agents: [
        { agent_id: "scout", agent_name: "Scout", visibility: "private", owner_user_id: "me" },
      ],
    });
    useSpaceRolesStore.setState({ bySpace: { [spaceId]: [role("all", "@everyone", true)] } });
    api.createConversation.mockResolvedValue(
      channel("mine", { kind: "agent", audience: "single" }),
    );
    const { onSaved } = show();
    fireEvent.click(screen.getByRole("radio", { name: "Agent" }));
    fireEvent.click(screen.getByRole("radio", { name: "Single" }));
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByText("Pick an agent.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Agent" }));
    fireEvent.click(await screen.findByRole("option", { name: "Scout" }));
    expect((nameField() as HTMLInputElement).value).toBe("Scout");
    expect(screen.queryByRole("checkbox", { name: "@everyone" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(agents.save).not.toHaveBeenCalled();
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "Scout", {
      kind: "agent",
      audience: "single",
      agentId: "scout",
      categoryId: null,
    });
  });

  it("says a private agent of the person's own becomes the Space's in a multi channel", async () => {
    auth.id = "me";
    agents.list.mockResolvedValue({
      agents: [
        { agent_id: "scout", agent_name: "Scout", visibility: "private", owner_user_id: "me" },
        { agent_id: "other", agent_name: "Theirs", visibility: "private", owner_user_id: "bo" },
      ],
    });
    show();
    fireEvent.click(screen.getByRole("radio", { name: "Agent" }));
    fireEvent.click(screen.getByRole("button", { name: "Agent" }));
    expect(screen.queryByRole("option", { name: "Theirs" })).toBeNull();
    fireEvent.click(await screen.findByRole("option", { name: "Scout" }));
    expect(screen.getByText("Scout becomes visible to everyone in the Space.")).toBeTruthy();
  });

  it("starts a direct chat with a member, with no name to give", async () => {
    auth.id = "me";
    api.createConversation.mockResolvedValue(channel("d", { audience: "direct" }));
    const { onSaved } = show();
    fireEvent.click(screen.getByRole("radio", { name: "Direct" }));
    expect(screen.queryByRole("textbox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByText("Pick who to talk to.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Person" }));
    expect(screen.queryByRole("option", { name: "Me" })).toBeNull();
    fireEvent.click(await screen.findByRole("option", { name: "Ana" }));
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(api.createConversation).toHaveBeenCalledWith(spaceId, "", {
      audience: "direct",
      userId: "ana",
      categoryId: null,
    });
  });

  it("offers a plain member only what their role lets them make", () => {
    useSpacesStore.setState({
      spaces: [
        {
          id: spaceId,
          role: "member",
          permissions: ["messages.read", "direct.start", "channels.create_single"],
        },
      ] as never,
    });
    show();
    expect(screen.queryByRole("radio", { name: "Voice" })).toBeNull();
    expect(screen.queryByRole("radio", { name: "Group" })).toBeNull();
    expect(screen.queryByRole("radio", { name: "Multi" })).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "Agent" }));
    expect(screen.queryByRole("radio", { name: "Single" })).toBeNull();
  });

  it("leaves a category it doesn't know out", async () => {
    api.createConversation.mockResolvedValue(channel("new"));
    show({ categoryId: "gone" });
    fireEvent.change(nameField(), { target: { value: "chat" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(api.createConversation).toHaveBeenCalledWith(spaceId, "chat", {
        kind: "text",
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
    const toggle = screen.getByRole("checkbox", { name: "@everyone" });
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("checkbox", { name: /Mods/ }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(toggle);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith({ ...hidden, overwrites: [] }));
    expect(api.setChannelOverwrites).toHaveBeenCalledWith(spaceId, "hidden", []);
  });
});
