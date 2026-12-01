import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Space = { id: string; is_default?: boolean; role?: string };

const world = vi.hoisted(() => ({
  spaces: [] as Space[],
  windowSpace: null as Space | null,
  identity: { personal: true, spaceId: "", key: "personal" },
  listeners: [] as ((next: { personal: boolean; spaceId: string }) => void)[],
  switchTo: vi.fn(),
  windowStore: undefined as unknown as { setState(state: Record<string, unknown>): void },
}));

vi.mock("@/features/app-windows", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({ identity: world.identity }));
  world.windowStore = store as never;
  return {
    onSpaceWindowSwitch: (listener: (next: { personal: boolean; spaceId: string }) => void) =>
      world.listeners.push(listener),
    spaceWindow: () => world.identity,
    switchSpaceWindow: (id: string, personal: boolean) => {
      world.switchTo(id, personal);
      world.identity = { personal, spaceId: id, key: personal ? "personal" : id };
      store.setState({ identity: world.identity });
      for (const listener of world.listeners) listener(world.identity);
    },
    useSpaceWindowStore: store,
  };
});
vi.mock("@/features/spaces", async () => {
  const { create } = await import("zustand");
  const spaces = create(() => ({ spaces: [] as Space[] }));
  return {
    useSpacesStore: Object.assign(
      (select: (state: { spaces: Space[] }) => unknown) => select({ spaces: world.spaces }),
      { getState: () => ({ spaces: world.spaces }), subscribe: spaces.subscribe },
    ),
    useWindowSpace: () => world.windowSpace,
  };
});

const { choosePlace, usePlace, useSharedSpaces, useSpacesSideFollowsSpaces } =
  await import("./place_store");

beforeEach(() => {
  world.spaces = [{ id: "home", is_default: true, role: "owner" }, { id: "team" }, { id: "club" }];
  world.windowSpace = null;
  world.switchTo.mockClear();
  act(() => choosePlace("personal"));
  world.switchTo.mockClear();
});
afterEach(cleanup);

describe("Personal and the shared Spaces", () => {
  it("lists only the shared Spaces", () => {
    expect(renderHook(() => useSharedSpaces()).result.current.map((space) => space.id)).toEqual([
      "team",
      "club",
    ]);
  });

  it("switches the window to the first shared Space, then back to Personal", () => {
    const { result } = renderHook(() => usePlace());
    expect(result.current).toBe("personal");
    act(() => choosePlace("spaces"));
    expect(world.switchTo).toHaveBeenLastCalledWith("team", false);
    expect(result.current).toBe("spaces");
    act(() => choosePlace("personal"));
    expect(world.switchTo).toHaveBeenLastCalledWith("home", true);
    expect(result.current).toBe("personal");
  });

  it("returns to the shared Space opened last", () => {
    act(() => choosePlace("spaces"));
    world.identity = { personal: false, spaceId: "club", key: "club" };
    for (const listener of world.listeners) listener(world.identity);
    act(() => choosePlace("personal"));
    world.switchTo.mockClear();
    act(() => choosePlace("spaces"));
    expect(world.switchTo).toHaveBeenLastCalledWith("club", false);
  });

  it("treats a shared window that shows the default Space as Personal", () => {
    act(() => choosePlace("spaces"));
    world.windowSpace = { id: "home", is_default: true };
    world.identity = { personal: false, spaceId: "home", key: "home" };
    expect(renderHook(() => usePlace()).result.current).toBe("personal");
  });

  it("stays put while Personal is chosen", () => {
    renderHook(() => useSpacesSideFollowsSpaces());
    expect(world.switchTo).not.toHaveBeenCalled();
  });

  it("moves a Personal window to a shared Space once the shared side is chosen", () => {
    act(() => choosePlace("spaces"));
    world.switchTo.mockClear();
    world.identity = { personal: true, spaceId: "", key: "personal" };
    act(() => world.windowStore.setState({ identity: world.identity }));
    renderHook(() => useSpacesSideFollowsSpaces());
    expect(world.switchTo).toHaveBeenCalledWith(expect.any(String), false);
  });
});
