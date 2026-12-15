import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMember, SpaceRoleDef } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({ roles: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));

import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import {
  memberColor,
  memberRoles,
  prepareMemberCan,
  spaceCan,
  useMemberColors,
  useSpaceCan,
  useSpaceRoles,
  useSpaceRolesStore,
} from "./use_space_roles";

const role = (id: string, position: number, patch: Partial<SpaceRoleDef> = {}) =>
  ({ id, position, color: "", is_default: false, permissions: [], ...patch }) as SpaceRoleDef;
const member = (user_id: string, role_ids: string[] = []) =>
  ({ user_id, role: "member", role_ids }) as unknown as SpaceMember;
const space = (patch: Partial<Space>) => ({ id: "sp", role: "member", ...patch }) as Space;

const loadMembers = vi.fn(async () => undefined);

beforeEach(() => {
  api.roles.mockReset();
  loadMembers.mockClear();
  useSpaceRolesStore.setState({ bySpace: {} });
  useSpacesStore.setState({ spaces: [], membersBySpace: {}, loadMembers } as never);
});

afterEach(cleanup);

describe("a Space's roles", () => {
  it("loads them once, highest first, however many ask at once", async () => {
    api.roles.mockResolvedValue([role("low", 1), role("high", 5), role("mid", 3)]);
    await Promise.all([
      useSpaceRolesStore.getState().load("sp"),
      useSpaceRolesStore.getState().load("sp"),
    ]);
    expect(api.roles).toHaveBeenCalledTimes(1);
    expect(useSpaceRolesStore.getState().bySpace.sp?.map((item) => item.id)).toEqual([
      "high",
      "mid",
      "low",
    ]);
  });

  it("are read when a view first needs them", async () => {
    api.roles.mockResolvedValue([role("a", 1)]);
    const { result } = renderHook(() => useSpaceRoles("sp"));
    expect(result.current).toBeUndefined();
    await waitFor(() => expect(result.current?.map((item) => item.id)).toEqual(["a"]));
  });

  it("gives each member the color of their highest colored role", async () => {
    useSpaceRolesStore.setState({
      bySpace: {
        sp: [
          role("top", 9),
          role("mods", 5, { color: "#f00" }),
          role("crew", 3, { color: "#0f0" }),
          role("everyone", 0, { is_default: true, color: "#00f" }),
        ],
      },
    });
    useSpacesStore.setState({
      membersBySpace: { sp: [member("ana", ["top", "crew", "mods"]), member("bo", ["top"])] },
    } as never);
    const { result } = renderHook(() => useMemberColors("sp"));
    expect([...result.current]).toEqual([["ana", "#f00"]]);
    expect(memberRoles(undefined, [])).toEqual([]);
    expect(memberColor(member("cy"), useSpaceRolesStore.getState().bySpace.sp)).toBe("");
  });

  it("keeps the owner’s workspace tools without personal Space membership controls", () => {
    const personal = space({ role: "owner", is_personal: true, permissions: ["administrator"] });
    expect(spaceCan(personal, "roles.manage")).toBe(false);
    expect(spaceCan(personal, "space.invite")).toBe(false);
    expect(spaceCan(personal, "members.remove")).toBe(false);
    expect(spaceCan(personal, "channels.manage")).toBe(true);
    expect(spaceCan(personal, "projects.create")).toBe(true);
    expect(spaceCan(personal, "artifacts.write")).toBe(true);
  });

  it("knows what a member may do by default and what an owner or admin may do", () => {
    expect(spaceCan(undefined, "messages.read")).toBe(false);
    expect(spaceCan(space({}), "messages.write")).toBe(true);
    expect(spaceCan(space({}), "roles.manage")).toBe(false);
    expect(spaceCan(space({ role: "owner" }), "space.delete")).toBe(true);
    expect(spaceCan(space({ permissions: ["administrator"] }), "roles.manage")).toBe(true);
    useSpacesStore.setState({ spaces: [space({ permissions: ["roles.manage"] })] } as never);
    expect(renderHook(() => useSpaceCan("sp", "roles.manage")).result.current).toBe(true);
  });

  it("loads only what a permission check still lacks", async () => {
    api.roles.mockResolvedValue([]);
    await prepareMemberCan("sp");
    expect(loadMembers).toHaveBeenCalledWith("sp");
    expect(api.roles).toHaveBeenCalledWith("sp");
    loadMembers.mockClear();
    api.roles.mockClear();
    useSpacesStore.setState({ membersBySpace: { sp: [] } } as never);
    await prepareMemberCan("sp");
    expect(loadMembers).not.toHaveBeenCalled();
    expect(api.roles).not.toHaveBeenCalled();
  });
});
