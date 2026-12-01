import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

vi.mock("@/features/agents", () => ({
  readDeviceState: async () => null,
  updateDeviceState: async () => undefined,
}));

vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: { label: string; children: ReactNode }) => (
    <section aria-label={props.label}>{props.children}</section>
  ),
}));

vi.mock("./BottomBarItems", async () => {
  const { Activity } = await import("lucide-react");
  const { bottomBarItemIds } = await import("./bottom_bar_store");
  const ends: Record<string, "start" | "end"> = {
    agents: "start",
    server: "start",
    space: "start",
  };
  return {
    bottomBarItems: Object.fromEntries(
      bottomBarItemIds.map((id) => [
        id,
        {
          label: `Item ${id}`,
          description: `About ${id}`,
          icon: Activity,
          side: ends[id] ?? "end",
          Item: () => null,
        },
      ]),
    ),
  };
});

const { BottomBarSettings } = await import("./BottomBarSettings");
const { bottomBarDefaults, useBottomBar } = await import("./bottom_bar_store");

function show() {
  return render(
    <TooltipProvider>
      <BottomBarSettings />
    </TooltipProvider>,
  );
}

const names = (list: string) =>
  within(screen.getByRole("list", { name: list }))
    .queryAllByRole("listitem")
    .map((item) => item.getAttribute("data-reorder-item"));

beforeEach(() => useBottomBar.setState({ ...bottomBarDefaults }));
afterEach(cleanup);

describe("bottom bar settings", () => {
  it("shows the bar's two ends and the items left out, without a reset while unchanged", () => {
    show();
    expect(names("Left end")).toEqual(["agents", "server"]);
    expect(names("Right end")).toEqual(["branch", "zoom", "shortcuts", "info"]);
    expect(names("More items")).toContain("search");
    expect(screen.queryByRole("region", { name: "Default layout" })).toBeNull();
  });

  it("adds a left-out item to its own end", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Add Item search to the bar" }));
    expect(useBottomBar.getState().end).toEqual(["branch", "zoom", "shortcuts", "info", "search"]);
    fireEvent.click(screen.getByRole("button", { name: "Add Item space to the bar" }));
    expect(useBottomBar.getState().start).toEqual(["agents", "server", "space"]);
  });

  it("removes an item from the bar and resets the layout", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Remove Item zoom from the bar" }));
    expect(useBottomBar.getState().end).toEqual(["branch", "shortcuts", "info"]);
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));
    expect(useBottomBar.getState().end).toEqual(bottomBarDefaults.end);
  });

  it("moves an item along the bar with the arrow keys", () => {
    show();
    const server = screen.getByLabelText("Item server. Arrow keys move it along the bar.");
    fireEvent.keyDown(server, { key: "ArrowLeft" });
    expect(useBottomBar.getState().start).toEqual(["server", "agents"]);
    fireEvent.keyDown(screen.getByLabelText("Item server. Arrow keys move it along the bar."), {
      key: "ArrowLeft",
    });
    expect(useBottomBar.getState().start).toEqual(["server", "agents"]);
    fireEvent.keyDown(screen.getByLabelText("Item server. Arrow keys move it along the bar."), {
      key: "ArrowRight",
    });
    expect(useBottomBar.getState().start).toEqual(["agents", "server"]);
    fireEvent.keyDown(screen.getByLabelText("Item agents. Arrow keys move it along the bar."), {
      key: "Enter",
    });
    expect(useBottomBar.getState().start).toEqual(["agents", "server"]);
  });

  it("says so when an end is empty or everything is in the bar", () => {
    useBottomBar.setState({ start: [], end: [...bottomBarDefaults.known] });
    show();
    expect(screen.getByText("Drag items here")).toBeTruthy();
    expect(screen.getByText("Everything is in the bar")).toBeTruthy();
  });
});
