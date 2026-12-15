import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SpaceWindowBridge } from "./SpaceWindowBridge";
import { useSpacesStore } from "./list/use_spaces_store";

const windows = vi.hoisted(() => ({
  current: { spaceId: "s1" as string | null },
  stop: vi.fn(),
  startProfileWindow: vi.fn(),
  switchSpaceWindow: vi.fn(),
}));

vi.mock("@/features/app-windows", () => ({
  startProfileWindow: () => {
    windows.startProfileWindow();
    return windows.stop;
  },
  spaceWindow: () => windows.current,
  switchSpaceWindow: windows.switchSpaceWindow,
}));

describe("keeping the window's Space in step with the Space list", () => {
  beforeEach(() => {
    windows.current = { spaceId: "s1" };
    windows.startProfileWindow.mockClear();
    windows.stop.mockClear();
    windows.switchSpaceWindow.mockClear();
    useSpacesStore.setState({ spaces: [], snapshotReady: false });
  });

  afterEach(() => cleanup());

  it("starts the profile window and stops it when it goes away", () => {
    const { unmount } = render(<SpaceWindowBridge />);
    expect(windows.startProfileWindow).toHaveBeenCalledTimes(1);
    unmount();
    expect(windows.stop).toHaveBeenCalledTimes(1);
  });

  it("changes nothing until the list has loaded", () => {
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
  });

  it("keeps a window on a Space that still exists", () => {
    useSpacesStore.setState({ spaces: [{ id: "s1" }] as never, snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
  });

  it("returns Home after losing access to the current Space", () => {
    useSpacesStore.setState({ spaces: [{ id: "s2" }] as never, snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).toHaveBeenCalledWith(null);
  });

  it("keeps Home selected when Spaces load", () => {
    windows.current = { spaceId: null };
    useSpacesStore.setState({ spaces: [{ id: "s2" }] as never, snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
  });

  it("opens the account’s personal Space even when it is not first", () => {
    windows.current = { spaceId: null };
    useSpacesStore.setState({
      spaces: [{ id: "s1" }, { id: "mine", is_personal: true }] as never,
      snapshotReady: true,
    });
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).toHaveBeenCalledWith("mine");
  });

  it("leaves a window with no Space when the account has none", () => {
    useSpacesStore.setState({ spaces: [], snapshotReady: true });
    render(<SpaceWindowBridge />);
    expect(windows.switchSpaceWindow).toHaveBeenCalledWith(null);
  });
});
