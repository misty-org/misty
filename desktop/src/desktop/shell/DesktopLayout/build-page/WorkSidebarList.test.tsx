import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { WorkSidebarList } from "./WorkSidebarList";

beforeEach(() => {
  window.localStorage.clear();
});
afterEach(cleanup);

it("folds a repo without opening it", () => {
  const onOpen = vi.fn();
  render(
    <TooltipProvider>
      <WorkSidebarList
        activity={{ id: "activity", title: "Activity", rows: [] }}
        workspaces={{
          id: "workspaces",
          title: "Workspaces",
          rows: [
            { id: "repo", title: "Misty", count: 2, icon: null, onOpen },
            { id: "tree", title: "main", count: 0, icon: null, onOpen, depth: 1 },
          ],
        }}
      />
    </TooltipProvider>,
  );
  expect(screen.getByRole("heading", { name: "Workspaces 1" })).toBeTruthy();
  expect(screen.getByRole("heading", { name: "Activity 0" })).toBeTruthy();
  expect(screen.queryByRole("separator")).toBeNull();
  const fold = screen.getByRole("button", { name: "Collapse Misty" });
  const repo = screen.getByRole("button", { name: "Misty" });
  expect(repo.querySelector('[data-slot="nav-row-count"]')?.textContent).toBe("2");
  expect(screen.getByRole("button", { name: "main" }).textContent).toBe("main0");
  fireEvent.click(fold);
  expect(screen.queryByText("main")).toBeNull();
  expect(onOpen).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Expand Misty" }));
  expect(screen.getByText("main")).toBeTruthy();
});

it("renders Workspaces, Activity, Bots in fixed order without move buttons", () => {
  const { container } = render(
    <TooltipProvider>
      <WorkSidebarList
        workspaces={{ id: "workspaces", title: "Workspaces", rows: [] }}
        activity={{ id: "activity", title: "Activity", rows: [] }}
        bots={{
          id: "bots",
          title: "Bots",
          rows: [{ id: "bot:b1", title: "Researcher", icon: null, onOpen: vi.fn() }],
        }}
      />
    </TooltipProvider>,
  );

  const sectionIds = () =>
    Array.from(container.querySelectorAll("[data-sidebar-section]")).map((el) =>
      el.getAttribute("data-sidebar-section"),
    );

  expect(sectionIds()).toEqual(["workspaces", "activity", "bots"]);
  expect(screen.queryByRole("button", { name: /^Move .* (up|down)$/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Collapse Bots" }));
  expect(screen.queryByRole("button", { name: "Researcher" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Expand Bots" }));
  expect(screen.getByRole("button", { name: "Researcher" })).toBeTruthy();
});
