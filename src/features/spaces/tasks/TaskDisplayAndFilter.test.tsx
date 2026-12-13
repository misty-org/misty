import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { FormFactorProvider, TooltipProvider } from "@misty/ui";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { TaskFilterMenu } from "./TaskFilters";
import type { TaskDisplay } from "./task_display";
import { manualSort, type TaskFilter } from "./task_view";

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
        people={{ members: [], agents: [] }}
        labels={[]}
        me="u1"
        onFilter={() => {}}
      />
    </TooltipProvider>,
  );
  expect(screen.getByRole("button", { name: "Filter, 1 on" })).toBeTruthy();
});

it("renders Layout as a 2-column ChoiceList on touch without clipping", () => {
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
  expect(timelineRadio.closest("[data-slot='choice-list']")).toBeTruthy();
  fireEvent.click(timelineRadio);
  expect(onLayoutChange).toHaveBeenCalledWith("timeline");
});
