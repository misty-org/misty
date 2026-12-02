import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMember, SpaceRoleDef } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  roles: vi.fn(),
  updateRole: vi.fn(),
  createRole: vi.fn(),
  reorderRoles: vi.fn(),
  deleteRole: vi.fn(),
  setMemberRoles: vi.fn(),
}));
const notices = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { TooltipProvider } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { RolesPage } from "./RolesPage";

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
  is_default: false,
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

function show(target: Space = space) {
  const nav = { space: target, page: "roles" as const, onPage: vi.fn(), onClose: vi.fn() };
  return render(
    <TooltipProvider>
      <RolesPage nav={nav} />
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

describe("roles page", () => {
  it("lists Everyone, then the roles with how many people have each", () => {
    show();
    expect(screen.getByText("Everyone")).toBeTruthy();
    expect(screen.getByText("Mods")).toBeTruthy();
    expect(screen.getByText("1 person")).toBeTruthy();
    expect(screen.getByText("Nobody yet")).toBeTruthy();
  });

  it("loads the members when they aren't known yet", () => {
    useSpacesStore.setState({ membersBySpace: {} } as never);
    show();
    expect(loadMembers).toHaveBeenCalledWith("s1");
  });

  it("says there are no roles yet when only Everyone exists", () => {
    useSpaceRolesStore.setState({ bySpace: { s1: [everyone] } });
    show();
    expect(screen.getByText("No roles yet")).toBeTruthy();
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
    expect(await screen.findByRole("textbox", { name: "Role name" })).toBeTruthy();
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

  it("hides New role from someone who can't manage roles", () => {
    show({ ...space, role: "member", permissions: ["messages.read"] });
    expect(screen.queryByRole("button", { name: "New role" })).toBeNull();
  });

  it("moves a role down from its menu", async () => {
    show();
    openMenu(screen.getByRole("button", { name: "More for Mods" }));
    expect(screen.queryByRole("menuitem", { name: "Move up" })).toBeNull();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Move down" }));
    expect(api.reorderRoles).toHaveBeenCalledWith("s1", ["helpers", "mods"]);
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

  it("offers no menu on roles at or above a moderator's own", () => {
    useSpacesStore.setState({
      membersBySpace: {
        s1: [member({ user_id: "me", name: "Me", role_ids: ["helpers"] })],
      },
    } as never);
    show({ ...space, role: "member", permissions: ["roles.manage"] });
    expect(screen.queryByRole("button", { name: "More for Mods" })).toBeNull();
    expect(screen.queryByRole("button", { name: "More for Helpers" })).toBeNull();
  });
});

describe("a role's details", () => {
  async function openRole(name: string) {
    fireEvent.click(screen.getByText(name));
  }

  it("turns a permission on and saves it", async () => {
    show();
    await openRole("Helpers");
    fireEvent.click(screen.getByRole("switch", { name: "Invite people" }));
    expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { permissions: ["space.invite"] });
    expect(
      useSpaceRolesStore.getState().bySpace.s1?.find((r) => r.id === "helpers")?.permissions,
    ).toEqual(["space.invite"]);
  });

  it("turns a permission off", async () => {
    useSpaceRolesStore.setState({
      bySpace: { s1: [everyone, mods, { ...helpers, permissions: ["space.invite", "ask.run"] }] },
    });
    show();
    await openRole("Helpers");
    fireEvent.click(screen.getByRole("switch", { name: "Invite people" }));
    expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { permissions: ["ask.run"] });
  });

  it("says so when a change wasn't saved, and reloads the roles", async () => {
    api.updateRole.mockRejectedValue(new Error("no"));
    show();
    await openRole("Helpers");
    fireEvent.click(screen.getByRole("switch", { name: "Anyone can @mention it" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "The role wasn't saved.",
        tone: "error",
      }),
    );
    expect(api.roles).toHaveBeenCalledWith("s1");
  });

  it("renames a role on Enter, trimming it", async () => {
    show();
    await openRole("Helpers");
    const field = screen.getByRole("textbox", { name: "Role name" });
    fireEvent.change(field, { target: { value: "  Crew  " } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.blur(field);
    expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { name: "Crew" });
  });

  it("puts the name back when it is left empty", async () => {
    show();
    await openRole("Helpers");
    const field = screen.getByRole("textbox", { name: "Role name" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "   " } });
    fireEvent.blur(field);
    expect(field.value).toBe("Helpers");
    expect(api.updateRole).not.toHaveBeenCalled();
  });

  it("picks a color and lists the role apart", async () => {
    show();
    await openRole("Helpers");
    fireEvent.click(screen.getByRole("switch", { name: "Listed apart in the member list" }));
    expect(api.updateRole).toHaveBeenCalledWith("s1", "helpers", { hoist: true });
    const colors = screen.getByRole("radiogroup", { name: "Role color" });
    const swatches = within(colors).getAllByRole("radio");
    fireEvent.click(swatches[1]!);
    expect(api.updateRole).toHaveBeenLastCalledWith("s1", "helpers", {
      color: expect.stringMatching(/^#/),
    });
    fireEvent.click(within(colors).getByRole("radio", { name: "No color" }));
    expect(api.updateRole).toHaveBeenLastCalledWith("s1", "helpers", { color: "" });
  });

  it("gives the role to someone and takes it from someone", async () => {
    show();
    await openRole("Mods");
    expect(screen.getByText("Ana")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Take Mods from Ana" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenCalledWith("s1", "ana", []));
    expect(loadMembers).toHaveBeenCalledWith("s1");
    openMenu(screen.getByRole("button", { name: /Add/ }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Bo" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenCalledWith("s1", "bo", ["mods"]));
  });

  it("says nobody has a role yet", async () => {
    show();
    await openRole("Helpers");
    expect(screen.getByText("Nobody has it yet")).toBeTruthy();
  });

  it("says so when someone's roles weren't changed", async () => {
    api.setMemberRoles.mockRejectedValue(new Error("no"));
    show();
    await openRole("Mods");
    fireEvent.click(screen.getByRole("button", { name: "Take Mods from Ana" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "That person's roles weren't changed.",
        tone: "error",
      }),
    );
  });

  it("shows Everyone's permissions without a name, people or delete", async () => {
    show();
    await openRole("Everyone");
    expect(screen.queryByRole("textbox", { name: "Role name" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete role" })).toBeNull();
    expect(screen.getByRole("switch", { name: "Administrator" })).toBeTruthy();
  });

  it("deletes the open role and goes back to the list", async () => {
    show();
    await openRole("Helpers");
    fireEvent.click(screen.getByRole("button", { name: "Delete role" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.deleteRole).toHaveBeenCalledWith("s1", "helpers"));
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Role name" })).toBeNull());
  });

  it("goes back to the list", async () => {
    show();
    await openRole("Helpers");
    fireEvent.click(screen.getByRole("button", { name: "Back to roles" }));
    expect(screen.getByText("Everyone")).toBeTruthy();
  });

  it("locks a role above the person's own", async () => {
    useSpacesStore.setState({
      membersBySpace: { s1: [member({ user_id: "me", name: "Me", role_ids: ["helpers"] })] },
    } as never);
    show({ ...space, role: "member", permissions: ["roles.manage"] });
    await openRole("Mods");
    expect((screen.getByRole("textbox", { name: "Role name" }) as HTMLInputElement).disabled).toBe(
      true,
    );
    expect(screen.queryByRole("button", { name: "Delete role" })).toBeNull();
  });
});
