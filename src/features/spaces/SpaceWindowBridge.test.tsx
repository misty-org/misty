import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SpaceWindowBridge } from "./SpaceWindowBridge";
import { useSpacesStore } from "./list/use_spaces_store";

const windows = vi.hoisted(() => ({
  current: { personal: false, spaceId: "s1" },
  stop: vi.fn(),
  startProfileWindow: vi.fn(),
  notePersonalSpace: vi.fn(),
  preferredDefaultSpace: vi.fn((spaces: { id: string }[]): { id: string } | undefined => spaces[0]),
  switchSpaceWindow: vi.fn(),
}));

vi.mock("@/features/app-windows", () => ({
  startProfileWindow: () => {
    windows.startProfileWindow();
    return windows.stop;
  },
  notePersonalSpace: windows.notePersonalSpace,
  preferredDefaultSpace: windows.preferredDefaultSpace,
  spaceWindow: () => windows.current,
  switchSpaceWindow: windows.switchSpaceWindow,
}));

describe("keeping the window's Space in step with the Space list", () => {
  beforeEach(() => {
    windows.current = { personal: false, spaceId: "s1" };
    Object.values(windows).forEach((value) => typeof value === "function" && value.mockClear());
    useSpacesStore.setState({ spaces: [], snapshotReady: false });
  });

  afterEach(() => cleanup());

  it("starts the profile window and stops it when it goes away", () => {
    const { unmount } = render(<SpaceWindowBridge />);
    expect(windows.startProfileWindow).toHaveBeenCalledTimes(1);
    unmount();
    expect(windows.stop).toHaveBeenCalledTimes(1);
  });

  it("names no Personal Space until the list has loaded", () => {
    render(<SpaceWindowBridge />);
    expect(windows.notePersonalSpace).toHaveBeenLastCalledWith(null);
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
  });

  it("notes the Personal Space and keeps a window on a Space that still exists", () => {
    useSpacesStore.setState({ spaces: [{ id: "s1" }] as never, snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.notePersonalSpace).toHaveBeenLastCalledWith({ id: "s1" });
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
  });

  it("moves a window off a Space the person is no longer in", () => {
    useSpacesStore.setState({ spaces: [{ id: "s2" }] as never, snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).toHaveBeenCalledWith("", true);
  });

  it("leaves a Personal window alone", () => {
    windows.current = { personal: true, spaceId: "" };
    windows.preferredDefaultSpace.mockReturnValueOnce(undefined);
    useSpacesStore.setState({ spaces: [{ id: "s2" }] as never, snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.notePersonalSpace).toHaveBeenLastCalledWith(null);
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
  });
});
