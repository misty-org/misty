import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useContext } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

vi.mock("@/features/agents", () => ({
  readDeviceState: async () => null,
  updateDeviceState: async () => undefined,
}));

vi.mock("./PluginStatus", () => ({
  PluginStatusStart: () => <span>Left plugin</span>,
  PluginStatusEnd: () => <span>Right plugin</span>,
}));
vi.mock("./StatusUsage", () => ({ UsageVisibilityOptions: () => <span>Provider options</span> }));

const opened = vi.hoisted(() => [] as unknown[]);

vi.mock("./BottomBarItems", async () => {
  const { bottomBarItemIds } = await import("./bottom_bar_store");
  const { BottomBarOpenContext } = await import("./bottom_bar_open_context");
  return {
    BottomBarOpenContext,
    bottomBarItems: Object.fromEntries(
      bottomBarItemIds.map((id) => [
        id,
        {
          label: `Item ${id}`,
          Item: function Item() {
            const open = useContext(BottomBarOpenContext);
            return (
              <button type="button" onClick={() => open({ id } as never)}>
                {`Show ${id}`}
              </button>
            );
          },
        },
      ]),
    ),
  };
});

const { WorkspaceBottomBar } = await import("./WorkspaceBottomBar");
const { bottomBarDefaults, useBottomBar } = await import("./bottom_bar_store");

const { BottomBarModeContext } = await import("./bottom_bar_open_context");
function show(mode: "workbench" | "terminal" | "humans" = "humans") {
  return render(
    <TooltipProvider>
      <BottomBarModeContext.Provider value={{ mode, openSurface: vi.fn() }}>
        <WorkspaceBottomBar gridColumn={2} onOpen={(view) => opened.push(view)} />
      </BottomBarModeContext.Provider>
    </TooltipProvider>,
  );
}

beforeEach(() => {
  opened.length = 0;
  useBottomBar.setState({ ...bottomBarDefaults });
});
afterEach(cleanup);

describe("the window's bottom bar", () => {
  it("shows the person's items at each end, and lets them open pages", () => {
    show();
    const start = screen.getByRole("toolbar", { name: "Window bar start" });
    expect(within(start).getByRole("button", { name: "Show server" })).toBeTruthy();
    const end = screen.getByRole("toolbar", { name: "Window bar end" });
    expect(within(end).getByRole("button", { name: "Show zoom" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show search" })).toBeNull();
    fireEvent.click(within(end).getByRole("button", { name: "Show zoom" }));
    expect(opened).toEqual([{ id: "zoom" }]);
  });

  it("keeps the usage roster and attention outside the scrollable controls", () => {
    show("workbench");
    const end = screen.getByRole("toolbar", { name: "Window bar end" });
    for (const id of ["awake", "blame", "ports", "resources", "machines", "floating", "terminal"]) {
      expect(within(end).getByRole("button", { name: "Show " + id })).toBeTruthy();
    }
    expect(screen.getByText("Left plugin").closest('[data-slot="status-usage"]')).toBeTruthy();
    expect(screen.getByText("Right plugin")).toBeTruthy();
    expect(screen.getByText("Show usage").closest('[data-slot="status-usage"]')).toBeTruthy();
    expect(
      screen.getByText("Show attention").closest('[data-slot="status-attention"]'),
    ).toBeTruthy();
  });

  it("uses one visibility menu on either side and keeps the other items when hiding one", async () => {
    show("workbench");
    fireEvent.contextMenu(screen.getByText("Show server"));
    const ports = await screen.findByRole("menuitemcheckbox", { name: "Item ports" });
    fireEvent.click(ports);
    expect(screen.queryByText("Show ports")).toBeNull();
    expect(useBottomBar.getState().end).toContain("resources");
    expect(useBottomBar.getState().start).toContain("server");
    fireEvent.click(screen.getByText("Reset to default"));
    expect(useBottomBar.getState().end).toContain("ports");
  });

  it("shows the shared bottom bar in Chat while preserving mode-only preferences", () => {
    const view = show("humans");
    const end = screen.getByRole("toolbar", { name: "Window bar end" });
    for (const id of ["awake", "ports", "resources", "machines", "floating", "terminal"]) {
      expect(within(end).getByRole("button", { name: "Show " + id })).toBeTruthy();
    }
    expect(screen.getByText("Left plugin").closest('[data-slot="status-usage"]')).toBeTruthy();
    expect(screen.getByText("Right plugin")).toBeTruthy();
    expect(screen.getByText("Show usage").closest('[data-slot="status-usage"]')).toBeTruthy();
    expect(
      screen.getByText("Show attention").closest('[data-slot="status-attention"]'),
    ).toBeTruthy();
    expect(screen.queryByText("Show blame")).toBeNull();
    expect(useBottomBar.getState().end).toContain("blame");
    view.unmount();

    show("terminal");
    expect(screen.queryByText("Show floating")).toBeNull();
    expect(screen.queryByText("Show blame")).toBeNull();
    expect(useBottomBar.getState().end).toContain("floating");
    expect(useBottomBar.getState().end).toContain("blame");
  });

  it("follows a changed layout", () => {
    useBottomBar.setState({ start: ["search"], end: [] });
    show();
    expect(screen.getByRole("button", { name: "Show search" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show server" })).toBeNull();
  });
});
