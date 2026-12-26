import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { InboxItem } from "@misty/work/tasks/project_types";
import type { TeamSetup } from "@misty/work/tasks/task_types";
import {
  goTo,
  held,
  open,
  openAll,
  press,
  server,
  sidebar,
  task,
  view,
} from "./TasksPage.test_support";

it("opens on the person's own tasks, and lists the Space's places and their teams beside them", async () => {
  open();
  expect(await screen.findByText("Fix the header")).toBeTruthy();
  expect(screen.queryByText("Write the launch post")).toBeNull();
  expect(screen.queryByText("Book the train")).toBeNull();
  const names = sidebar()
    .getAllByRole("button")
    .map((button) => button.textContent);
  for (const place of ["Inbox", "My tasks", "Calendar", "Home", "Projects", "Views", "More"])
    expect(names).toContain(place);
  expect(names).toContain("Website");
  expect(names).toContain("Mobile");
  // One the person isn't in stands under Teams, not here.
  expect(names).not.toContain("Finance");
  expect(names).not.toContain("Triage");
});

it("keeps each team's tasks to its own place", async () => {
  open();
  await screen.findByText("Fix the header");
  goTo("Tasks", 0);
  expect(await screen.findByText("Write the launch post")).toBeTruthy();
  expect(screen.queryByText("Swipe back")).toBeNull();
  expect(screen.queryByText("Someday")).toBeNull();
  fireEvent.click(view("Backlog"));
  expect(screen.getByText("Someday")).toBeTruthy();
  goTo("Tasks", 1);
  expect(await screen.findByText("Swipe back")).toBeTruthy();
  expect(screen.queryByText("Fix the header")).toBeNull();
});

it("gives a team that uses triage a place for it, with how many wait there", async () => {
  server.setups = [
    { team_id: "site", triage: true, cycle_weeks: 0, columns: [], fields: [] },
  ] as Partial<TeamSetup>[];
  server.tasks = [...held(), task("web-7", "Dark mode?", { status: "triage" })];
  open();
  await screen.findByText("Fix the header");
  goTo(/^Triage/);
  expect(await screen.findByText("Dark mode?")).toBeTruthy();
  expect(screen.queryByText("Fix the header")).toBeNull();
  press("j");
  press("1");
  await waitFor(() =>
    expect(server.updateTask).toHaveBeenCalledWith(
      "studio",
      "web-7",
      expect.objectContaining({ status: expect.not.stringMatching("triage") }),
    ),
  );
});

it("opens a project from the Space's list, with its tasks in a tab", async () => {
  open();
  await screen.findByText("Fix the header");
  goTo("Projects", 0);
  fireEvent.click(await screen.findByText("One plan pricing"));
  fireEvent.click(await screen.findByRole("radio", { name: "Tasks" }));
  expect(await screen.findByText("Fix the header")).toBeTruthy();
  expect(screen.queryByText("Write the launch post")).toBeNull();
});

it("reads the inbox with the keyboard, and takes a delete back with ⌘Z", async () => {
  server.inbox = [
    {
      id: "news-1",
      space_id: "studio",
      kind: "comment",
      task: held()[1],
      actor_user_id: "sam",
      data: { body: "I can take this" },
      news: 1,
      at: "2026-12-20T10:00:00Z",
    },
  ] as unknown as InboxItem[];
  open();
  await screen.findByText("Fix the header");
  goTo(/^Inbox/);
  expect(await screen.findByText("Sam: I can take this")).toBeTruthy();
  press("j");
  await waitFor(() =>
    expect(server.updateInboxItem).toHaveBeenCalledWith("studio", "news-1", { read: true }),
  );
  press("Backspace");
  await waitFor(() => expect(screen.queryByText("Sam: I can take this")).toBeNull());
  // Looking at a task writes nothing in it.
  await new Promise((done) => setTimeout(done, 50));
  expect(server.updateTask).not.toHaveBeenCalled();
  expect(server.deleteInboxItem).toHaveBeenCalledWith("studio", "news-1");
  press("z", { metaKey: true });
  expect(await screen.findByText("Sam: I can take this")).toBeTruthy();
  expect(server.restoreInbox).toHaveBeenCalledWith("studio", ["news-1"]);
});

it("follows a link to the calendar once, and shows the tasks on it", async () => {
  open("/calendar");
  const calendar = await screen.findByRole("list", { name: "Calendar" });
  expect(within(calendar).getByText(/WEB-1 2026-12-28 mine/)).toBeTruthy();
  expect(within(calendar).getByText(/WEB-2 no day theirs/)).toBeTruthy();
  expect(screen.getByLabelText("Address").textContent).toBe("/tasks");
  goTo("My tasks");
  expect(await screen.findByText("Fix the header")).toBeTruthy();
  expect(screen.queryByRole("list", { name: "Calendar" })).toBeNull();
});

it("follows a link into a team or a project", async () => {
  open("/tasks?team=app");
  expect(await screen.findByText("Swipe back")).toBeTruthy();
  cleanup();
  open("/tasks?project=pricing");
  expect(await screen.findByRole("radio", { name: "Tasks" })).toBeTruthy();
  expect(screen.getAllByText("One plan pricing").length).toBeGreaterThan(0);
});

it("moves a task's day on the calendar and takes it back with ⌘Z", async () => {
  open("/tasks?view=calendar");
  fireEvent.click(await screen.findByRole("button", { name: "Move WEB-1" }));
  await waitFor(() =>
    expect(server.updateTask).toHaveBeenLastCalledWith("studio", "web-1", { due_on: "2027-01-02" }),
  );
  expect(await screen.findByText(/WEB-1 2027-01-02/)).toBeTruthy();
  fireEvent.keyDown(screen.getByRole("list", { name: "Calendar" }), { key: "z", metaKey: true });
  await waitFor(() =>
    expect(server.updateTask).toHaveBeenLastCalledWith("studio", "web-1", { due_on: "2026-12-28" }),
  );
});

it("plans time for a task without leaving its list", async () => {
  server.planTask.mockResolvedValue({ when: "Mon, Dec 28, 9 AM", undo: vi.fn() });
  open("/tasks?view=calendar");
  fireEvent.click(await screen.findByRole("button", { name: "Plan WEB-2" }));
  await waitFor(() =>
    expect(server.planTask).toHaveBeenCalledWith(expect.objectContaining({ id: "web-2" })),
  );
});

it("starts a task from C, and puts it where the page shows it", async () => {
  open();
  await screen.findByText("Fix the header");
  press("c");
  const dialog = await screen.findByRole("dialog", { name: "New task" });
  expect(within(dialog).getByRole("button", { name: "Assignee" }).textContent).toContain("Alex");
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Task title" }), {
    target: { value: "Ship it" },
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Create task" }));
  await waitFor(() =>
    expect(server.createTask).toHaveBeenCalledWith(
      "studio",
      expect.objectContaining({ title: "Ship it", team_id: "site", assignee_user_id: "me" }),
    ),
  );
  expect(await screen.findByText("Ship it")).toBeTruthy();
});

it("changes every picked task from the keyboard, and takes it all back at once", async () => {
  await openAll();
  press("j");
  press("x");
  press("j");
  press("x");
  expect(screen.getByText("2 selected")).toBeTruthy();
  press("p");
  fireEvent.click(await screen.findByRole("option", { name: /Urgent/ }));
  await waitFor(() => expect(server.updateTask).toHaveBeenCalledTimes(2));
  expect(server.updateTask.mock.calls.every(([, , change]) => change.priority === "urgent")).toBe(
    true,
  );
  await waitFor(() => expect(held().filter((item) => item.priority === "urgent")).toHaveLength(2));
  await new Promise((done) => setTimeout(done));
  press("z", { metaKey: true });
  await waitFor(() => expect(server.updateTask).toHaveBeenCalledTimes(4));
  expect(held().some((item) => item.priority === "urgent")).toBe(false);
});

it("keeps a filter as a view everyone in the Space can open", async () => {
  await openAll();
  press("f");
  fireEvent.change(await screen.findByRole("combobox"), { target: { value: "high" } });
  fireEvent.click(await screen.findByRole("option", { name: /Priority: High/ }));
  await waitFor(() => expect(screen.queryByText("Fix the header")).toBeNull());
  press("Escape");
  fireEvent.click(screen.getByRole("button", { name: "Save as view" }));
  const dialog = await screen.findByRole("dialog", { name: "New view" });
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Name" }), {
    target: { value: "Loud ones" },
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Create view" }));
  await waitFor(() =>
    expect(server.createView).toHaveBeenCalledWith(
      "studio",
      expect.objectContaining({ name: "Loud ones", kind: "tasks", shared: true }),
    ),
  );
  expect(await screen.findByText("Write the launch post")).toBeTruthy();
  expect(screen.queryByText("Fix the header")).toBeNull();
});

it("starts a new task with what the filter asks for, and breaks down only what it shows", async () => {
  await openAll();
  press("f");
  fireEvent.change(await screen.findByRole("combobox"), { target: { value: "high" } });
  fireEvent.click(await screen.findByRole("option", { name: /Priority: High/ }));
  await waitFor(() => expect(screen.queryByText("Fix the header")).toBeNull());
  press("Escape");
  press("i", { metaKey: true });
  const breakdown = await screen.findByRole("complementary", { name: "Breakdown" });
  expect(within(breakdown).queryByText("Alex")).toBeNull();
  expect(within(breakdown).getByText("No one")).toBeTruthy();
  press("c");
  const dialog = await screen.findByRole("dialog", { name: "New task" });
  expect(within(dialog).getByRole("button", { name: "Priority" }).textContent).toContain("High");
});

it("takes keys while nothing has the focus, but not from behind a dialog", async () => {
  await openAll();
  press("c");
  await screen.findByRole("dialog", { name: "New task" });
  press("g");
  press("m");
  expect(screen.getByText("Write the launch post")).toBeTruthy();
});

it("offers a task's workspace from its menu", async () => {
  const start = vi.fn();
  const workspaceFor = vi.fn(() => ({ attached: false, onClick: start }));
  open("/tasks", { workspaceFor });
  fireEvent.contextMenu(await screen.findByText("Fix the header"));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Start workspace" }));
  expect(workspaceFor).toHaveBeenCalledWith({
    id: "web-1",
    teamId: "site",
    key: "WEB-1",
    title: "Fix the header",
  });
  expect(start).toHaveBeenCalledOnce();
});
