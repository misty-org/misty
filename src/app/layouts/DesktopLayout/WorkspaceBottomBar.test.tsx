import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useContext } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

vi.mock("@/features/agents", () => ({
  readDeviceState: async () => null,
  updateDeviceState: async () => undefined,
}));

const opened = vi.hoisted(() => [] as unknown[]);

vi.mock("./BottomBarItems", async () => {
  const { Activity } = await import("lucide-react");
  const { bottomBarItemIds } = await import("./bottom_bar_store");
  const { BottomBarOpenContext } = await import("./bottom_bar_open_context");
  return {
    BottomBarOpenContext,
    bottomBarItems: Object.fromEntries(
      bottomBarItemIds.map((id) => [
        id,
        {
          label: `Item ${id}`,
          description: "",
          icon: Activity,
          side: "end",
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

function show() {
  return render(
    <TooltipProvider>
      <WorkspaceBottomBar gridColumn={2} onOpen={(view) => opened.push(view)} />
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
    expect(within(start).getByRole("button", { name: "Show agents" })).toBeTruthy();
    expect(within(start).getByRole("button", { name: "Show server" })).toBeTruthy();
    const end = screen.getByRole("toolbar", { name: "Window bar end" });
    expect(within(end).getByRole("button", { name: "Show zoom" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show search" })).toBeNull();
    fireEvent.click(within(end).getByRole("button", { name: "Show branch" }));
    expect(opened).toEqual([{ id: "branch" }]);
  });

  it("follows a changed layout", () => {
    useBottomBar.setState({ start: ["search"], end: [] });
    show();
    expect(screen.getByRole("button", { name: "Show search" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show agents" })).toBeNull();
  });
});
