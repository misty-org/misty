import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useSelfUpdate } from "@/features/updater/self_update";
import { StatusAttention } from "./StatusAttention";

const world = vi.hoisted(() => ({ check: vi.fn() }));
vi.mock("@/features/updater", async () => ({
  ...(await import("@/features/updater/self_update")),
  ...(await import("@/features/updater/update_progress")),
  checkSelfUpdate: world.check,
}));

const initial = "/spaces/team/docs/edited?mode=view#here";
function Location() {
  const location = useLocation();
  return (
    <output>
      {location.pathname} {location.state?.from}
    </output>
  );
}
const show = () =>
  render(
    <TooltipProvider>
      <MemoryRouter initialEntries={[initial]}>
        <StatusAttention />
        <Location />
      </MemoryRouter>
    </TooltipProvider>,
  );
beforeEach(() => {
  world.check.mockReset().mockResolvedValue(undefined);
  useSelfUpdate.setState(useSelfUpdate.getInitialState(), true);
});
afterEach(cleanup);

it("routes to the updater with a return path and shows update progress", () => {
  useSelfUpdate.setState({ phase: "downloading", received: 3, total: 4, version: "1.0.0" });
  show();
  const button = screen.getByRole("button", { name: "Downloading update" });
  expect(button.textContent).toBe("75%");
  fireEvent.click(button);
  fireEvent.click(screen.getByText("Downloading update"));
  expect(screen.getByRole("status").textContent).toBe(`/update ${initial}`);
  expect(world.check).not.toHaveBeenCalled();
});

it("suppresses missing release feeds and retries failed checks only on click", () => {
  useSelfUpdate.setState({ phase: "failed", error: "Expected valid release JSON" });
  show();
  expect(screen.queryByRole("button")).toBeNull();
  act(() => useSelfUpdate.setState({ error: "Network unavailable" }));
  fireEvent.click(screen.getByRole("button", { name: "Update check failed" }));
  expect(world.check).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Retry update check"));
  expect(world.check).toHaveBeenCalledOnce();
  expect(screen.getByRole("status").textContent?.trim()).toBe("/spaces/team/docs/edited");
});
