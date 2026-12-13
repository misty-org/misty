import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const spaces = vi.hoisted(() => ({
  state: { snapshotReady: false, error: null as string | null, load: vi.fn() },
}));

vi.mock("@/features/spaces", () => ({
  useSpacesStore: Object.assign(
    (pick: (state: typeof spaces.state) => unknown) => pick(spaces.state),
    { getState: () => spaces.state },
  ),
}));

const { MissingSpace } = await import("./MissingSpace");

afterEach(cleanup);

describe("a Space the phone can't find", () => {
  it("says it isn't available once the Spaces have loaded", () => {
    spaces.state = { snapshotReady: true, error: null, load: vi.fn() };
    render(<MissingSpace />);
    expect(screen.getByText("Space isn’t available")).toBeTruthy();
  });

  it("says the Spaces couldn't load and tries again", () => {
    const load = vi.fn().mockResolvedValue(undefined);
    spaces.state = { snapshotReady: false, error: "offline", load };
    render(<MissingSpace />);
    expect(screen.getByText("Spaces couldn’t load")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(load).toHaveBeenCalledWith({ force: true });
  });

  it("waits only while the Spaces are still loading", () => {
    spaces.state = { snapshotReady: false, error: null, load: vi.fn() };
    render(<MissingSpace />);
    expect(screen.queryByText("Space isn’t available")).toBeNull();
    expect(screen.queryByText("Spaces couldn’t load")).toBeNull();
  });
});
