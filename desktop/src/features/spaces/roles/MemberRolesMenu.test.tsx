import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMember, SpaceRoleDef } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({ roles: vi.fn(), setMemberRoles: vi.fn() }));
const notices = vi.hoisted(() => ({ useNotice: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
const blocks = vi.hoisted(() => ({
  blocked: [] as { user_id: string }[],
  blockPerson: vi.fn(async () => undefined),
  unblockPerson: vi.fn(async () => undefined),
}));
vi.mock("@/features/spaces/members/blocks", () => ({
  useBlocked: () => ({ data: blocks.blocked }),
  blockPerson: blocks.blockPerson,
  unblockPerson: blocks.unblockPerson,
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  useNotice: notices.useNotice,
}));

import { Button } from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { MemberRolesMenu } from "./MemberRolesMenu";
import { useSpaceRolesStore } from "./useSpaceRoles";

const role = (id: string, name: string, position: number, is_default = false) =>
  ({ id, name, position, is_default, color: "", permissions: [] }) as unknown as SpaceRoleDef;
const member = (user_id: string, name: string, role_ids: string[] = []) =>
  ({ user_id, name, role: "member", role_ids }) as unknown as SpaceMember;

const space = { id: "sp", role: "owner" } as Space;
const bo = member("bo", "Bo", ["crew"]);
const loadMembers = vi.fn(async () => undefined);

function show(target: Space = space) {
  render(
    <MemberRolesMenu space={target} member={bo}>
      <Button>Bo</Button>
    </MemberRolesMenu>,
  );
}

function open() {
  fireEvent.pointerDown(screen.getByRole("button", { name: "Bo" }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
}

beforeEach(() => {
  api.setMemberRoles.mockReset();
  api.setMemberRoles.mockResolvedValue(undefined);
  notices.useNotice.mockReset();
  loadMembers.mockClear();
  useSpaceRolesStore.setState({
    bySpace: {
      sp: [
        role("mods", "Mods", 5),
        role("crew", "Crew", 2),
        role("everyone", "@everyone", 0, true),
      ],
    },
  });
  useSpacesStore.setState({
    membersBySpace: { sp: [member("me", "Me", ["crew"]), bo] },
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("a member's roles menu", () => {
  it("gives and takes roles", async () => {
    show();
    open();
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Mods" }));
    await waitFor(() =>
      expect(api.setMemberRoles).toHaveBeenCalledWith("sp", "bo", ["crew", "mods"]),
    );
    await waitFor(() => expect(loadMembers).toHaveBeenCalledWith("sp"));
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Crew" }));
    await waitFor(() => expect(api.setMemberRoles).toHaveBeenLastCalledWith("sp", "bo", []));
  });

  it("raises a notice when the roles couldn't be changed", async () => {
    api.setMemberRoles.mockRejectedValue(new Error("no"));
    show();
    open();
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Mods" }));
    await waitFor(() =>
      expect(notices.useNotice).toHaveBeenLastCalledWith(true, {
        message: "Bo's roles couldn't be changed.",
        tone: "error",
        onDismiss: expect.any(Function),
      }),
    );
  });

  it("locks roles at or above a moderator's own", async () => {
    show({ id: "sp", role: "member", permissions: ["roles.manage"] } as Space);
    open();
    const mods = await screen.findByRole("menuitemcheckbox", { name: /Mods/ });
    expect(mods.getAttribute("aria-disabled") ?? mods.getAttribute("data-disabled")).not.toBeNull();
  });

  it("offers only Block to someone who can't manage roles, and Unblock once blocked", async () => {
    show({ id: "sp", role: "member", permissions: [] } as unknown as Space);
    open();
    expect(screen.queryByRole("menuitemcheckbox", { name: "Mods" })).toBeNull();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Block" }));
    await waitFor(() => expect(blocks.blockPerson).toHaveBeenCalledWith("bo"));
    cleanup();
    blocks.blocked = [{ user_id: "bo" }];
    show({ id: "sp", role: "member", permissions: [] } as unknown as Space);
    open();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Unblock" }));
    await waitFor(() => expect(blocks.unblockPerson).toHaveBeenCalledWith("bo"));
    blocks.blocked = [];
  });
});
