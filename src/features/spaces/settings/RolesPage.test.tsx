import { useState } from "react";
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
vi.mock("@/features/spaces/chat/sidebar/use_space_conversations", () => ({
  useSpaceConversations: () => ({
    conversations: channels.list,
    categories: [],
    upsert: channels.upsert,
    reload: channels.reload,
  }),
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { TooltipProvider } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { SpaceRolesSection, SpaceRolesView } from "./RolesPage";
import type { RolesPick } from "./roles_view_store";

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

function Roles({ space: target, start }: { space: Space; start: RolesPick }) {
  const [pick, setPick] = useState<RolesPick>(start);
  return <SpaceRolesView space={target} pick={pick} onPick={setPick} />;
}

function show(target: Space = space, start: RolesPick = { kind: "role", id: "helpers" }) {
  return render(
    <TooltipProvider>
      <Roles space={target} start={start} />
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
  api.setChannelOverwrites.mockImplementation(async (_space, id, overwrites) =>
    channel({ id, overwrites }),
  );
  channels.list = [channel({})];
  channels.upsert.mockReset();
  notices.notify.mockReset();
  loadMembers.mockClear();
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

function openMenu(trigger: HTMLElement) {
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: "mouse" });
}

describe("the Preferences section", () => {
  function section(onOpen = vi.fn(), target: Space = space) {
    render(
      <TooltipProvider>
        <SpaceRolesSection space={target} onOpen={onOpen} />
      </TooltipProvider>,
    );
    return onOpen;
  }

  it("lists the roles with how many people have each, then Everyone and channel access", () => {
    const onOpen = section();
    expect(screen.getByText("Mods")).toBeTruthy();
    expect(screen.getByText("1 person")).toBeTruthy();
    expect(screen.getByText("Nobody yet")).toBeTruthy();
    fireEvent.click(screen.getByText("Channel access"));
    expect(onOpen).toHaveBeenCalledWith({ kind: "channel", id: "general" });
    fireEvent.click(screen.getByText("Everyone"));
    expect(onOpen).toHaveBeenCalledWith({ kind: "role", id: "everyone" });
  });

  it("hides New role from someone who can't manage roles", () => {
    section(vi.fn(), { ...space, role: "member", permissions: ["messages.read"] });
    expect(screen.queryByRole("button", { name: "New role" })).toBeNull();
  });
});

describe("roles and access", () => {
  it("loads the members when they aren't known yet", () => {
    useSpacesStore.setState({ membersBySpace: {} } as never);
    show();
    expect(loadMembers).toHaveBeenCalledWith("s1");
  });

  it("makes a new role and opens it", async () => {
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

  it("moves a role up from its menu", async () => {
    show();
    openMenu(screen.getByRole("button", { name: "More for Helpers" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Move up" }));
    expect(api.reorderRoles).toHaveBeenCalledWith("s1", ["helpers", "mods"]);
  });

  it("deletes a role once confirmed", async () => {
    show();
    openMenu(screen.getByRole("button", { name: "More for Helpers" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete role" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Delete Helpers?")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.deleteRole).toHaveBeenCalledWith("s1", "helpers"));
  });

  it("turns a permission on and saves it", () => {
    show();
    fireEvent.click(screen.getByRole("switch", { name: "Invite people" }));
    expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { permissions: ["space.invite"] });
  });

  it("finds permissions by name", () => {
    show();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search permissions" }), {
      target: { value: "pin" },
    });
    expect(screen.getByRole("switch", { name: "Pin messages" })).toBeTruthy();
    expect(screen.queryByRole("switch", { name: "Invite people" })).toBeNull();
  });

  it("says so when a change wasn't saved, and reloads the roles", async () => {
    api.updateRole.mockRejectedValue(new Error("no"));
    show();
    fireEvent.click(screen.getByRole("switch", { name: "Anyone can @mention it" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "The role wasn't saved.",
        tone: "error",
      }),
    );
    expect(api.roles).toHaveBeenCalledWith("s1");
  });

  it("renames a role on Enter, trimming it", () => {
    show();
    const field = screen.getByRole("textbox", { name: "Role name" });
    fireEvent.change(field, { target: { value: "  Crew  " } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.blur(field);
    expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { name: "Crew" });
  });

  it("takes the role from someone", async () => {
    show(space, { kind: "role", id: "mods" });
    fireEvent.click(screen.getByRole("button", { name: "Take Mods from Ana" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenCalledWith("s1", "ana", []));
  });

  it("shows Everyone's permissions without a name, people or menu", () => {
    show(space, { kind: "role", id: "everyone" });
    expect(screen.queryByRole("textbox", { name: "Role name" })).toBeNull();
    expect(screen.queryByRole("button", { name: /More for/ })).toBeNull();
    expect(screen.getByRole("switch", { name: "Administrator" })).toBeTruthy();
  });

  it("locks a role above the person's own", () => {
    useSpacesStore.setState({
      membersBySpace: { s1: [member({ user_id: "me", name: "Me", role_ids: ["helpers"] })] },
    } as never);
    show({ ...space, role: "member", permissions: ["roles.manage"] }, { kind: "role", id: "mods" });
    expect((screen.getByRole("textbox", { name: "Role name" }) as HTMLInputElement).disabled).toBe(
      true,
    );
    expect(screen.queryByRole("button", { name: "More for Mods" })).toBeNull();
  });

  it("lets a role see a channel from the role's page", async () => {
    show();
    const choice = screen.getByRole("radiogroup", { name: "Helpers sees general" });
    fireEvent.click(within(choice).getByRole("radio", { name: "Allow" }));
    await waitFor(() =>
      expect(api.setChannelOverwrites).toHaveBeenCalledWith("s1", "general", [
        { role_id: "helpers", allow: ["messages.read"], deny: [] },
      ]),
    );
  });

  it("makes a channel private, keeping the person who did it in", async () => {
    show(space, { kind: "channel", id: "general" });
    fireEvent.click(screen.getByRole("switch", { name: "Private" }));
    await waitFor(() =>
      expect(api.setChannelOverwrites).toHaveBeenCalledWith("s1", "general", [
        { role_id: "everyone", allow: [], deny: ["messages.read"] },
        { user_id: "me", allow: ["messages.read"], deny: [] },
      ]),
    );
  });

  it("sets a permission for one person on a channel", async () => {
    channels.list = [
      channel({ overwrites: [{ user_id: "bo", allow: [], deny: ["messages.write"] }] }),
    ];
    show(space, { kind: "channel", id: "general" });
    const choice = screen.getByRole("radiogroup", { name: "Send messages for Bo" });
    expect(within(choice).getByRole("radio", { name: "Deny" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(within(choice).getByRole("radio", { name: "From roles" }));
    await waitFor(() => expect(api.setChannelOverwrites).toHaveBeenCalledWith("s1", "general", []));
  });
});
