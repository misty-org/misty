import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { FormFactorProvider, MenuTrigger, TooltipProvider } from "@misty/ui";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { TaskFilterBar } from "./TaskFilterBar";
import { TaskFilterMenu } from "./TaskFilterMenu";
import type { TaskPeople } from "./TaskFace";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskDisplay } from "@misty/work/tasks/task_display";
import { manualSort, noFilter, type TaskFilter } from "@misty/work/tasks/task_view";

afterEach(cleanup);

const baseDisplay: TaskDisplay = {
  layout: "list",
  scheduleLayout: "calendar",
  groupBy: "status",
  sort: manualSort,
  hidden: [],
  added: [],
  hiddenFields: [],
  showEmpty: false,
  showFinished: false,
  includeSubtasks: true,
  weekStart: 1,
  wrapTitles: false,
  showAllPerDay: false,
  folded: [],
  expanded: [],
};

/** As much of the page as the menu reads. */
const pageWith = (updateDisplay: (change: Partial<TaskDisplay>) => void) =>
  ({
    display: baseDisplay,
    layout: "list",
    updateDisplay,
    resetDisplay: () => {},
    displayOpen: true,
    setDisplayOpen: () => {},
    setPicked: () => {},
    setAddingTo: () => {},
    data: { setups: [] },
    list: {},
    placeProjects: [],
    placeCycles: [],
    ownTeams: [],
    teams: [],
    scope: { kind: "all" },
  }) as unknown as TasksPageState;

it("lays the list out, and shows or hides its facts with pills", () => {
  const onChange = vi.fn();
  render(
    <TooltipProvider>
      <TaskDisplayMenu s={pageWith(onChange)} finished />
    </TooltipProvider>,
  );
  const boardRadio = screen.getByRole("radio", { name: "Board" });
  expect(boardRadio.closest("[data-slot=row-group]")).toBeNull();
  expect(screen.getByRole("radio", { name: "List" }).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(boardRadio);
  expect(onChange).toHaveBeenCalledWith({ layout: "board" });
  const keysPill = screen.getByRole("button", { name: "Key" });
  expect(keysPill.getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(keysPill);
  expect(onChange).toHaveBeenCalledWith({ hidden: ["key"] });
  // Nothing here has a project or an estimate, so there is nothing to show or hide.
  expect(screen.queryByRole("button", { name: "Project" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Estimate" })).toBeNull();
});

const people = { members: [{ user_id: "u1", name: "Ada" }] } as TaskPeople;
const from = {
  members: people.members,
  labels: [],
  teams: [{ id: "p1", name: "Website" }],
  me: "u1",
};
const filtering = { from, tasks: [], people, setups: [] };

it("finds a choice of any fact by its name, and adds to what is picked", async () => {
  const onFilter = vi.fn();
  render(
    <TooltipProvider>
      <TaskFilterMenu
        {...filtering}
        filter={noFilter}
        onFilter={onFilter}
        trigger={<MenuTrigger kind="popover" label="Filter" />}
      />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Filter" }));
  expect(await screen.findByRole("option", { name: "Priority" })).toBeTruthy();
  expect(screen.queryByRole("option", { name: "Labels" })).toBeNull();
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "high" } });
  fireEvent.click(await screen.findByRole("option", { name: "Priority: High" }));
  expect(onFilter).toHaveBeenCalledWith({
    query: "",
    subjects: [{ subject: "priority", values: ["high"], negated: false }],
  });
});

it("says what a filter is, opens to change it, and clears or keeps it", () => {
  const filter: TaskFilter = {
    query: "",
    subjects: [
      { subject: "status", values: ["in_progress"], negated: false },
      { subject: "team", values: ["p1"], negated: true },
    ],
  };
  const onFilter = vi.fn();
  const onSave = vi.fn();
  const bar = (save?: () => void) => (
    <TooltipProvider>
      <TaskFilterBar
        {...filtering}
        filter={filter}
        onFilter={onFilter}
        search={{ current: null }}
        searching={false}
        onSearching={() => {}}
        onSave={save}
      />
    </TooltipProvider>
  );
  const { rerender } = render(bar(onSave));
  expect(screen.getByRole("button", { name: "Status filter" }).textContent).toBe(
    "Status is In progress",
  );
  fireEvent.click(screen.getByRole("button", { name: "Team filter" }));
  expect(screen.getByRole("button", { name: "Team filter" }).textContent).toBe(
    "Team is not Website",
  );
  fireEvent.click(screen.getByRole("option", { name: "Team is" }));
  expect(onFilter).toHaveBeenLastCalledWith({
    ...filter,
    subjects: [filter.subjects[0], { subject: "team", values: ["p1"], negated: false, all: false }],
  });
  fireEvent.click(screen.getByRole("option", { name: "Remove filter" }));
  expect(onFilter).toHaveBeenLastCalledWith({ ...filter, subjects: [filter.subjects[0]] });
  fireEvent.click(screen.getByRole("button", { name: "Save as view" }));
  expect(onSave).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  expect(onFilter).toHaveBeenLastCalledWith(noFilter);
  rerender(bar());
  expect(screen.queryByRole("button", { name: "Save as view" })).toBeNull();
});

it("shows the same two-column layout choices on touch", () => {
  const onChange = vi.fn();
  render(
    <FormFactorProvider value="touch" scope="local">
      <TooltipProvider>
        <TaskDisplayMenu s={pageWith(onChange)} finished />
      </TooltipProvider>
    </FormFactorProvider>,
  );
  const timelineRadio = screen.getByRole("radio", { name: "Timeline" });
  expect(timelineRadio.closest("[role=radiogroup]")?.classList.contains("grid-cols-2")).toBe(true);
  fireEvent.click(timelineRadio);
  expect(onChange).toHaveBeenCalledWith({ layout: "timeline" });
});
