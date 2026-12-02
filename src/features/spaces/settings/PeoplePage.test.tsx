import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Space,
  SpaceInvitation,
  SpaceMember,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  roles: vi.fn(),
  pendingInvitations: vi.fn(),
  revokeInvitation: vi.fn(),
  resendInvitation: vi.fn(),
  setMemberRoles: vi.fn(),
  inviteFriend: vi.fn(),
  invite: vi.fn(),
}));
const request = vi.hoisted(() => vi.fn());
const notices = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
  spaceRequest: request,
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { TooltipProvider } from "@misty/ui";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { PeoplePage } from "./PeoplePage";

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

function invitation(patch: Partial<SpaceInvitation>): SpaceInvitation {
  return {
    id: "inv",
    space_id: "s1",
    space_name: "Team",
    invited_email: "someone@example.com",
    invited_by_user_id: "me",
    expires_at: new Date(Date.now() + 5 * 86_400_000).toISOString(),
    created_at: "",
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

const loadMembers = vi.fn(async () => undefined);
const removeMember = vi.fn(async () => undefined);
const transferOwner = vi.fn(async () => undefined);

function openMenu(trigger: HTMLElement) {
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: "mouse" });
}

function show(target: Space = space) {
  const nav = { space: target, page: "people" as const, onPage: vi.fn(), onClose: vi.fn() };
  return render(
    <TooltipProvider>
      <PeoplePage nav={nav} />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  forgetSpaceResources();
  Object.values(api).forEach((mock) => mock.mockReset());
  request.mockReset();
  request.mockResolvedValue({ friends: [] });
  api.pendingInvitations.mockResolvedValue({ invitations: [] });
  api.setMemberRoles.mockResolvedValue(undefined);
  api.revokeInvitation.mockResolvedValue(undefined);
  notices.notify.mockReset();
  loadMembers.mockClear();
  removeMember.mockClear();
  transferOwner.mockReset();
  transferOwner.mockResolvedValue(undefined);
  useSpaceRolesStore.setState({
    bySpace: {
      s1: [
        role({ id: "everyone", name: "@everyone", position: 0, is_default: true }),
        role({ id: "mods", name: "Mods", position: 3 }),
        role({ id: "crew", name: "Crew", position: 2 }),
      ],
    },
  });
  useSpacesStore.setState({
    spaces: [space],
    membersBySpace: {
      s1: [
        member({ user_id: "me", name: "Me", role: "owner" }),
        member({ user_id: "ana", name: "Ana", role_ids: ["mods", "crew"] }),
        member({ user_id: "bo", name: "Bo" }),
      ],
    },
    loadMembers,
    removeMember,
    transferOwner,
  } as never);
});

afterEach(cleanup);

describe("people page", () => {
  it("lists members with their roles, owner first and the person marked as you", () => {
    show();
    expect(screen.getByText("Owner, you")).toBeTruthy();
    expect(screen.getByText("Mods, Crew")).toBeTruthy();
    expect(screen.getByText("Member")).toBeTruthy();
  });

  it("loads the members when they aren't known yet", () => {
    useSpacesStore.setState({ membersBySpace: {} } as never);
    show();
    expect(loadMembers).toHaveBeenCalledWith("s1");
  });

  it("narrows the list by name and says when nobody matches", () => {
    show();
    const search = screen.getByRole("searchbox", { name: "Search people" });
    fireEvent.change(search, { target: { value: "an" } });
    expect(screen.getByText("Ana")).toBeTruthy();
    expect(screen.queryByText("Bo")).toBeNull();
    fireEvent.change(search, { target: { value: "zed" } });
    expect(screen.getByText("Nobody by that name")).toBeTruthy();
  });

  it("shows pending invitations with when they expire", async () => {
    api.pendingInvitations.mockResolvedValue({
      invitations: [
        invitation({ id: "i1", invited_user_name: "Cy" }),
        invitation({
          id: "i2",
          invited_email: "dee@example.com",
          expires_at: new Date(Date.now() + 3_600_000).toISOString(),
        }),
      ],
    });
    show();
    expect(await screen.findByText("Cy")).toBeTruthy();
    expect(screen.getByText("Expires in 5 days")).toBeTruthy();
    expect(screen.getByText("dee@example.com")).toBeTruthy();
    expect(screen.getByText("Expires today")).toBeTruthy();
  });

  it("cancels an invitation", async () => {
    api.pendingInvitations.mockResolvedValue({
      invitations: [invitation({ id: "i1", invited_user_name: "Cy" })],
    });
    show();
    await screen.findByText("Cy");
    openMenu(screen.getByRole("button", { name: "Cy actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Cancel invitation" }));
    await waitFor(() => expect(api.revokeInvitation).toHaveBeenCalledWith("s1", "i1"));
  });

  it("says so when an invitation couldn't be cancelled", async () => {
    api.revokeInvitation.mockRejectedValue(new Error("no"));
    api.pendingInvitations.mockResolvedValue({
      invitations: [invitation({ id: "i1", invited_user_name: "Cy" })],
    });
    show();
    await screen.findByText("Cy");
    openMenu(screen.getByRole("button", { name: "Cy actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Cancel invitation" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "The invitation couldn't be cancelled. Try again.",
        tone: "error",
      }),
    );
  });

  it("copies a fresh link for an invitation", async () => {
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    api.resendInvitation.mockResolvedValue({ link: "https://misty.test/i/new" });
    api.pendingInvitations.mockResolvedValue({
      invitations: [invitation({ id: "i1", invited_user_name: "Cy" })],
    });
    show();
    await screen.findByText("Cy");
    openMenu(screen.getByRole("button", { name: "Cy actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy a new link" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("https://misty.test/i/new"));
    expect(notices.notify).toHaveBeenCalledWith({ message: "Invitation link copied" });
  });

  it("says so when a new link couldn't be made", async () => {
    api.resendInvitation.mockRejectedValue(new Error("no"));
    api.pendingInvitations.mockResolvedValue({
      invitations: [invitation({ id: "i1", invited_user_name: "Cy" })],
    });
    show();
    await screen.findByText("Cy");
    openMenu(screen.getByRole("button", { name: "Cy actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy a new link" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "A new link couldn't be made. Try again.",
        tone: "error",
      }),
    );
  });

  it("offers no new link for an invitation sent to an account", async () => {
    api.pendingInvitations.mockResolvedValue({
      invitations: [invitation({ id: "i1", invited_user_name: "Cy", by_account: true })],
    });
    show();
    await screen.findByText("Cy");
    openMenu(screen.getByRole("button", { name: "Cy actions" }));
    await screen.findByRole("menuitem", { name: "Cancel invitation" });
    expect(screen.queryByRole("menuitem", { name: "Copy a new link" })).toBeNull();
  });

  it("removes someone once confirmed", async () => {
    show();
    openMenu(screen.getByRole("button", { name: "Bo actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove from Space" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Remove Bo?")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(removeMember).toHaveBeenCalledWith("s1", "bo"));
  });

  it("makes someone the owner", async () => {
    show();
    openMenu(screen.getByRole("button", { name: "Bo actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Make owner" }));
    const dialog = await screen.findByRole("dialog", { name: "Make Bo the owner?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Make owner" }));
    await waitFor(() => expect(transferOwner).toHaveBeenCalledWith("s1", "bo"));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Make Bo the owner?" })).toBeNull(),
    );
  });

  it("says so when ownership wasn't moved, and Cancel closes it", async () => {
    transferOwner.mockRejectedValue(new Error("no"));
    show();
    openMenu(screen.getByRole("button", { name: "Bo actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Make owner" }));
    const dialog = await screen.findByRole("dialog", { name: "Make Bo the owner?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Make owner" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "Ownership wasn't moved. Try again.",
        tone: "error",
      }),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Make Bo the owner?" })).toBeNull(),
    );
  });

  it("gives someone a role from the Roles menu", async () => {
    show();
    openMenu(screen.getByRole("button", { name: "Bo actions" }));
    const roles = await screen.findByRole("menuitem", { name: "Roles" });
    fireEvent.pointerMove(roles);
    fireEvent.keyDown(roles, { key: "ArrowRight" });
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Crew" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenCalledWith("s1", "bo", ["crew"]));
    await waitFor(() => expect(loadMembers).toHaveBeenCalledWith("s1"));
  });

  it("says so when someone's roles couldn't be changed", async () => {
    api.setMemberRoles.mockRejectedValue(new Error("no"));
    show();
    openMenu(screen.getByRole("button", { name: "Ana actions" }));
    const roles = await screen.findByRole("menuitem", { name: "Roles" });
    fireEvent.keyDown(roles, { key: "ArrowRight" });
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Mods" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenCalledWith("s1", "ana", ["crew"]));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "Ana's roles couldn't be changed.",
        tone: "error",
      }),
    );
  });

  it("offers a plain member nothing to do to others and no invite", () => {
    show({ ...space, role: "member", permissions: ["messages.read"] });
    expect(screen.queryByRole("button", { name: /actions/ })).toBeNull();
    expect(screen.queryByRole("button", { name: "Invite people" })).toBeNull();
    expect(api.pendingInvitations).not.toHaveBeenCalled();
  });

  it("opens the invite dialog", async () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Invite people" }));
    expect(await screen.findByRole("dialog", { name: "Invite to Team" })).toBeTruthy();
  });
});
