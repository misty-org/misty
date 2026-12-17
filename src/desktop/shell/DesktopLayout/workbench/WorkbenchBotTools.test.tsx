import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { WorkbenchBotTools } from "./WorkbenchBotTools";
import { dedicatedMode } from "@/desktop/shell/DesktopLayout/shell_modes";

const calls = vi.hoisted(() => ({ open: vi.fn(), add: vi.fn() }));
vi.mock("@/features/app-windows", async () => {
  const { desktopPageFromRoute } = await import("@/features/app-windows/tabs/route_surface");
  return { desktopPageFromRoute };
});
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents", () => ({}));
vi.mock("@/desktop/shell/DesktopLayout/space_navigation", () => ({ openSidebarRoute: calls.open }));

afterEach(cleanup);

it("opens the selected Space's Workbench thread list without changing New bot", () => {
  const onOpen = vi.fn();
  const pane = render(<WorkbenchBotTools spaceId="Team one" onOpen={onOpen} onAdd={calls.add} />);
  fireEvent.click(screen.getByRole("button", { name: "Browse agent threads" }), { metaKey: true });
  expect(calls.open).toHaveBeenCalledExactlyOnceWith(
    "/spaces/Team%20one/agent-threads",
    onOpen,
    expect.objectContaining({ metaKey: true }),
  );
  expect(dedicatedMode(calls.open.mock.calls[0][0])).toBe("workbench");
  fireEvent.click(screen.getByRole("button", { name: "Bot groups" }));
  expect(calls.open).toHaveBeenLastCalledWith(
    "/spaces/Team%20one/workbench?botRoom=list",
    onOpen,
    expect.anything(),
  );
  expect(dedicatedMode(calls.open.mock.calls.at(-1)?.[0])).toBe("workbench");
  expect(calls.add).not.toHaveBeenCalled();
  pane.rerender(<WorkbenchBotTools spaceId="" onOpen={onOpen} onAdd={calls.add} />);
  expect(screen.queryByRole("button", { name: "Browse agent threads" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Bot groups" })).toBeNull();
  expect(dedicatedMode("/home/agent-threads")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "New bot" }));
  expect(calls.add).toHaveBeenCalledOnce();
});
