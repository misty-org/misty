import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { FormFactorProvider, TooltipProvider } from "@misty/ui";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { TaskFilterMenu } from "./TaskFilters";
import type { TaskDisplay } from "@misty/work/tasks/task_display";
import { manualSort, type TaskFilter } from "@misty/work/tasks/task_view";

afterEach(cleanup);

const baseDisplay: TaskDisplay = {
  layout: "list",
  scheduleLayout: "calendar",
  groupBy: "status",
  sort: manualSort,
  hidden: [],
  hiddenFields: [],
  includeSubtasks: true,
  weekStart: 1,
  wrapTitles: false,
  showAllPerDay: false,
  folded: [],
  expanded: [],
};

it("renders View options with layout switcher and compact TogglePills", () => {
  const onChange = vi.fn();
  const onLayoutChange = vi.fn();
  render(
    <TooltipProvider>
      <TaskDisplayMenu
        display={baseDisplay}
        layout="list"
        fields={[]}
        open
        onOpenChange={() => {}}
        onLayoutChange={onLayoutChange}
        onChange={onChange}
        onReset={() => {}}
      />
    </TooltipProvider>,
  );
  const boardRadio = screen.getByRole("radio", { name: "Board" });
  expect(boardRadio.closest("[data-slot=row-group]")).toBeNull();
  expect(screen.getByRole("radio", { name: "List" }).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(boardRadio);
  expect(onLayoutChange).toHaveBeenCalledWith("board");
  const keysPill = screen.getByRole("button", { name: "Task keys" });
  expect(keysPill.getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(keysPill);
  expect(onChange).toHaveBeenCalledWith({ hidden: ["key"] });
});

it("announces the active filter count on TaskFilterMenu trigger", () => {
  const filter: TaskFilter = {
    query: "",
    subjects: [{ subject: "status", values: ["in_progress"], negated: false }],
  };
  render(
    <TooltipProvider>
      <TaskFilterMenu
        filter={filter}
        tasks={[]}
        people={{ members: [] }}
        labels={[]}
        me="u1"
        onFilter={() => {}}
      />
    </TooltipProvider>,
  );
  expect(screen.getByRole("button", { name: "Filter, 1 on" })).toBeTruthy();
});

it("shows the same two-column layout choices on touch", () => {
  const onLayoutChange = vi.fn();
  render(
    <FormFactorProvider value="touch" scope="local">
      <TooltipProvider>
        <TaskDisplayMenu
          display={baseDisplay}
          layout="list"
          fields={[]}
          open
          onOpenChange={() => {}}
          onLayoutChange={onLayoutChange}
          onChange={() => {}}
          onReset={() => {}}
        />
      </TooltipProvider>
    </FormFactorProvider>,
  );
  const timelineRadio = screen.getByRole("radio", { name: "Timeline" });
  expect(timelineRadio.closest("[role=radiogroup]")?.classList.contains("grid-cols-2")).toBe(true);
  fireEvent.click(timelineRadio);
  expect(onLayoutChange).toHaveBeenCalledWith("timeline");
});
