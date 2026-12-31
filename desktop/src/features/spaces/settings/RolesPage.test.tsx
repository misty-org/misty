import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Space,
  SpaceConversation,
  SpaceMember,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  roles: vi.fn(),
  updateRole: vi.fn(),
  createRole: vi.fn(),
  reorderRoles: vi.fn(),
  deleteRole: vi.fn(),
  setMemberRoles: vi.fn(),
  setChannelOverwrites: vi.fn(),
  pendingInvitations: vi.fn(),
}));
const channels = vi.hoisted(() => ({
  list: [] as unknown[],
  upsert: vi.fn(),
  reload: vi.fn(async () => undefined),
}));
const notices = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@/features/spaces/chat/sidebar/useSpaceConversations", () => ({
  useSpaceConversations: () => ({
    conversations: channels.list,
    categories: [],
    upsert: channels.upsert,
    reload: channels.reload,
  }),
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { useSpaceRolesStore } from "@/features/spaces/roles/useSpaceRoles";
import { SpaceSettings } from "./SpaceSettings";
import { useRolesView, type RolesPick } from "./rolesViewStore";

function role(patch: Partial<SpaceRoleDef>): SpaceRoleDef {
  return {
    id: "role",
    space_id: "s1",
    name: "Role",
    color: "",
    position: 1,
    hoist: false,
    mentionable: false,
    permissions: [],
    is_default: false,
    created_at: "",
    updated_at: "",
    ...patch,
  };
}

function member(patch: Partial<SpaceMember>): SpaceMember {
  return {
    space_id: "s1",
    user_id: "u",
    name: "U",
    email: "",
    role: "member",
    joined_at: "",
    read_message_seq: 0,
    ...patch,
  };
}

const space: Space = {
  id: "s1",
  owner_user_id: "me",
  name: "Team",
  role: "owner",
  member_count: 3,
  pending_count: 0,
  is_shared: true,
  created_at: "",
  updated_at: "",
};

const everyone = role({ id: "everyone", name: "@everyone", position: 0, is_default: true });
const mods = role({ id: "mods", name: "Mods", position: 3, color: "#ff0000" });
const helpers = role({ id: "helpers", name: "Helpers", position: 2 });

const loadMembers = vi.fn(async () => undefined);

function channel(patch: Partial<SpaceConversation>): SpaceConversation {
  return {
    id: "general",
    kind: "text",
    space_id: "s1",
    title: "general",
    created_by_user_id: "me",
    participants: [],
    overwrites: [],
    created_at: "",
    updated_at: "",
    ...patch,
  };
}

function show(target: Space = space, start: RolesPick = { kind: "role", id: "helpers" }) {
  useRolesView.getState().show(target.id, start);
  return render(
    <TooltipProvider>
      <SpaceSettings space={target} page="roles" onClose={vi.fn()} />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.roles.mockResolvedValue([everyone, mods, helpers]);
  api.updateRole.mockResolvedValue(undefined);
  api.reorderRoles.mockResolvedValue(undefined);
  api.deleteRole.mockResolvedValue(undefined);
  api.setMemberRoles.mockResolvedValue(undefined);
  api.pendingInvitations.mockResolvedValue([]);
  api.setChannelOverwrites.mockImplementation(async (_space, id, overwrites) =>
    channel({ id, overwrites }),
  );
  channels.list = [channel({})];
  channels.upsert.mockReset();
  notices.notify.mockReset();
  loadMembers.mockClear();
  useRolesView.setState({ bySpace: {} });
  useSpaceRolesStore.setState({ bySpace: { s1: [everyone, mods, helpers] } });
  useSpacesStore.setState({
    spaces: [space],
    membersBySpace: {
      s1: [
        member({ user_id: "me", name: "Me", role: "owner" }),
        member({ user_id: "ana", name: "Ana", role_ids: ["mods"] }),
        member({ user_id: "bo", name: "Bo" }),
      ],
    },
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("roles and channel access in SpaceSettings", () => {
  it("loads the members when they aren't known yet", () => {
    useSpacesStore.setState({ membersBySpace: {} } as never);
    show();
    expect(loadMembers).toHaveBeenCalledWith("s1");
  });

  it("lists roles and channels directly in the sidebar and makes a new role on Customize", async () => {
    api.createRole.mockImplementation(async () => {
      const made = role({ id: "new", name: "New role", position: 4 });
      useSpaceRolesStore.getState().set("s1", [everyone, mods, helpers, made]);
      return made;
    });
    api.roles.mockResolvedValue([
      everyone,
      mods,
      helpers,
      role({ id: "new", name: "New role", position: 4 }),
    ]);
    show();
    expect(screen.getByText("Mods")).toBeTruthy();
    expect(screen.getByText("general")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "New role" }));
    expect(api.createRole).toHaveBeenCalledWith("s1", { name: "New role", permissions: [] });
    await waitFor(() =>
      expect((screen.getByRole("textbox", { name: "Role name" }) as HTMLInputElement).value).toBe(
        "New role",
      ),
    );
  });

  it("says so when a new role couldn't be made", async () => {
    api.createRole.mockRejectedValue(new Error("no"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "New role" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "The role wasn't made. Try again.",
        tone: "error",
      }),
    );
  });

  it("reorders a role from the sidebar with Alt+Shift+ArrowUp", () => {
    show();
    fireEvent.keyDown(screen.getByRole("button", { name: /Helpers/ }), {
      key: "ArrowUp",
      altKey: true,
      shiftKey: true,
    });
    expect(api.reorderRoles).toHaveBeenCalledWith("s1", ["helpers", "mods"]);
  });

  it("deletes a role once confirmed from Customize", async () => {
    show();
    fireEvent.click(screen.getByRole("radio", { name: "Customize" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Delete Helpers?")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.deleteRole).toHaveBeenCalledWith("s1", "helpers"));
  });

  it("stages permission edits and saves or discards via the Save changes bar", async () => {
    show();
    expect(screen.queryByRole("alertdialog", { name: "Unsaved changes" })).toBeNull();
    fireEvent.click(screen.getByRole("switch", { name: "Invite people" }));
    expect(api.updateRole).not.toHaveBeenCalled();

    const bar = screen.getByRole("alertdialog", { name: "Unsaved changes" });
    fireEvent.click(within(bar).getByRole("button", { name: "Discard" }));
    expect(screen.queryByRole("alertdialog", { name: "Unsaved changes" })).toBeNull();

    fireEvent.click(screen.getByRole("switch", { name: "Invite people" }));
    fireEvent.click(
      within(screen.getByRole("alertdialog", { name: "Unsaved changes" })).getByRole("button", {
        name: "Save changes",
      }),
    );
    await waitFor(() =>
      expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", {
        permissions: ["space.invite"],
      }),
    );
  });

  it("finds permissions by name", () => {
    show();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search permissions" }), {
      target: { value: "pin" },
    });
    expect(screen.getByRole("switch", { name: "Pin messages" })).toBeTruthy();
    expect(screen.queryByRole("switch", { name: "Invite people" })).toBeNull();
  });

  it("renames a role from Customize and saves on Save changes", async () => {
    show();
    fireEvent.click(screen.getByRole("radio", { name: "Customize" }));
    const field = screen.getByRole("textbox", { name: "Role name" });
    fireEvent.change(field, { target: { value: "  Crew  " } });
    expect(api.updateRole).not.toHaveBeenCalled();
    fireEvent.click(
      within(screen.getByRole("alertdialog", { name: "Unsaved changes" })).getByRole("button", {
        name: "Save changes",
      }),
    );
    await waitFor(() =>
      expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { name: "Crew" }),
    );
  });

  it("takes the role from someone in the Members tab", async () => {
    show(space, { kind: "role", id: "mods" });
    fireEvent.click(screen.getByRole("radio", { name: "Members (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "Take Mods from Ana" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenCalledWith("s1", "ana", []));
  });

  it("shows Everyone's permissions without Customize or Members tabs", () => {
    show(space, { kind: "role", id: "everyone" });
    expect(screen.queryByRole("radio", { name: "Customize" })).toBeNull();
    expect(screen.getByRole("switch", { name: "Administrator" })).toBeTruthy();
  });

  it("locks a role above the person's own", () => {
    useSpacesStore.setState({
      membersBySpace: { s1: [member({ user_id: "me", name: "Me", role_ids: ["helpers"] })] },
    } as never);
    show({ ...space, role: "member", permissions: ["roles.manage"] }, { kind: "role", id: "mods" });
    fireEvent.click(screen.getByRole("radio", { name: "Customize" }));
    expect((screen.getByRole("textbox", { name: "Role name" }) as HTMLInputElement).disabled).toBe(
      true,
    );
    expect(screen.queryByRole("button", { name: "Delete" })).toBeNull();
  });

  it("stages channel permission overwrites without a Private toggle and saves on Save changes", async () => {
    channels.list = [
      channel({ overwrites: [{ user_id: "bo", allow: [], deny: ["messages.write"] }] }),
    ];
    show(space, { kind: "channel", id: "general" });
    expect(screen.queryByRole("switch", { name: "Private" })).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "Bo" }));
    const choice = screen.getByRole("radiogroup", { name: "Send messages for Bo" });
    expect(within(choice).getByRole("radio", { name: "Deny" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(within(choice).getByRole("radio", { name: "From roles" }));
    expect(api.setChannelOverwrites).not.toHaveBeenCalled();

    fireEvent.click(
      within(screen.getByRole("alertdialog", { name: "Unsaved changes" })).getByRole("button", {
        name: "Save changes",
      }),
    );
    await waitFor(() => expect(api.setChannelOverwrites).toHaveBeenCalledWith("s1", "general", []));
  });
});
