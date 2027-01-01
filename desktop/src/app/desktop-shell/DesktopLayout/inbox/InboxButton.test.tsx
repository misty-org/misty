import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { useSelfUpdate } from "@features/account/updater/selfUpdate";
import { InboxButton } from "./InboxButton";

const world = vi.hoisted(() => ({ check: vi.fn() }));
vi.mock("@features/account/updater", async () => ({
  ...(await import("@features/account/updater/selfUpdate")),
  ...(await import("@features/account/updater/updateProgress")),
  checkSelfUpdate: world.check,
}));

vi.mock("@features/automations/workflowsWaiting", () => ({
  useWorkflowsWaiting: () => [],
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
        <InboxButton side="left" />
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
  fireEvent.click(screen.getByRole("button", { name: "Inbox (1)" }));
  expect(screen.getByText("75% done")).toBeTruthy();
  fireEvent.click(screen.getByText("Downloading update"));
  expect(screen.getByRole("status").textContent).toBe(`/update ${initial}`);
  expect(world.check).not.toHaveBeenCalled();
});

it("suppresses missing release feeds and retries failed checks only on click", () => {
  useSelfUpdate.setState({ phase: "failed", error: "Expected valid release JSON" });
  show();
  expect(screen.getByRole("button", { name: "Inbox" })).toBeTruthy();
  act(() => useSelfUpdate.setState({ error: "Network unavailable" }));
  fireEvent.click(screen.getByRole("button", { name: "Inbox (1)" }));
  expect(world.check).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Retry update check"));
  expect(world.check).toHaveBeenCalledOnce();
  expect(screen.getByRole("status").textContent?.trim()).toBe("/spaces/team/docs/edited");
});
