import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { InboxItem, SavedView, TeamCycle } from "@misty/work/tasks/project_types";
import { defaultColumns, type TeamSetup } from "@misty/work/tasks/task_types";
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

const setup = (more: Partial<TeamSetup> = {}) =>
  ({
    team_id: "site",
    triage: true,
    cycle_weeks: 0,
    columns: defaultColumns,
    fields: [],
    ...more,
  }) as TeamSetup;
const news = (id: string, more: Partial<InboxItem> = {}) =>
  ({
    id,
    space_id: "studio",
    kind: "comment",
    task: held()[1],
    actor_user_id: "sam",
    data: { body: id },
    news: 1,
    at: "2026-12-20T10:00:00Z",
    ...more,
  }) as unknown as InboxItem;
const openInbox = async (...items: InboxItem[]) => {
  server.inbox = items;
  open();
  await screen.findByText("Fix the header");
  goTo(/^Inbox/);
};
const pickIn = async (group: string, choice: string) => {
  fireEvent.keyDown(screen.getByRole("button", { name: /^Filter/ }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: group }));
  fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: choice }));
};

it("asks for a priority before a task leaves triage, and then accepts it with one", async () => {
  server.setups = [setup({ triage_priority: true })];
  server.tasks = [...held(), task("web-7", "Dark mode?", { status: "triage" })];
  open();
  await screen.findByText("Fix the header");
  goTo(/^Triage/);
  await screen.findByText("Dark mode?");
  press("j");
  press("1");
  expect(await screen.findByPlaceholderText("Pick a priority first…")).toBeTruthy();
  expect(server.updateTask).not.toHaveBeenCalled();
  expect(screen.queryByRole("option", { name: /No priority/ })).toBeNull();
  fireEvent.click(screen.getByRole("option", { name: /High/ }));
  await waitFor(() =>
    expect(server.updateTask).toHaveBeenCalledWith(
      "studio",
      "web-7",
      expect.objectContaining({ status: "todo", priority: "high" }),
    ),
  );
  expect(await screen.findByText("Nothing to look at")).toBeTruthy();
});

it("narrows the inbox, and deletes only what is listed", async () => {
  await openInbox(
    news("said"),
    news("given", { kind: "assigned", data: {} }),
    news("seen", { read_at: "2026-12-20T11:00:00Z" }),
  );
  await screen.findByText("Sam: said");
  await pickIn("Type", "Comments");
  press("Escape");
  await waitFor(() => expect(screen.queryByText(/assigned/)).toBeNull());
  expect(screen.getByText("Sam: said")).toBeTruthy();
  press("Backspace", { shiftKey: true });
  await waitFor(() => expect(server.deleteInboxItem).toHaveBeenCalledWith("studio", "seen"));
  expect(server.deleteInboxItem).toHaveBeenCalledOnce();
  expect(server.clearInbox).not.toHaveBeenCalled();
});

it("leaves read items out of the inbox, but keeps the open one", async () => {
  await openInbox(news("said"), news("seen", { read_at: "2026-12-20T11:00:00Z" }));
  await screen.findByText("Sam: seen");
  press("V", { shiftKey: true });
  fireEvent.click(await screen.findByRole("switch", { name: "Show read" }));
  await waitFor(() => expect(screen.queryByText("Sam: seen")).toBeNull());
  fireEvent.click(screen.getByText("Sam: said"));
  await waitFor(() =>
    expect(server.updateInboxItem).toHaveBeenCalledWith("studio", "said", { read: true }),
  );
  expect(screen.getByText("Sam: said")).toBeTruthy();
});

it("lists views of tasks and of projects apart", async () => {
  const saved = (id: string, kind: SavedView["kind"], name: string, at: string) => ({
    id,
    space_id: "studio",
    owner_user_id: "me",
    shared: true,
    can_manage: true,
    revision: 1,
    position: 0,
    icon: "",
    tone: 0,
    description: "",
    config: {},
    kind,
    name,
    created_at: at,
    updated_at: at,
  });
  server.views = [
    saved("v1", "tasks", "Loud ones", "2026-12-02T10:00:00Z"),
    saved("v2", "tasks", "Bugs", "2026-12-01T10:00:00Z"),
    saved("v3", "projects", "Late projects", "2026-12-01T10:00:00Z"),
  ];
  open();
  await screen.findByText("Fix the header");
  goTo("Views", 0);
  const list = within(await screen.findByRole("main"));
  expect(await list.findByText("Loud ones")).toBeTruthy();
  expect(list.queryByText("Late projects")).toBeNull();
  fireEvent.click(view("Projects"));
  expect(await list.findByText("Late projects")).toBeTruthy();
  expect(list.queryByText("Loud ones")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "New view" }));
  expect(await screen.findByRole("dialog", { name: "New view" })).toBeTruthy();
});

it("makes a project with its milestones", async () => {
  server.createProject.mockImplementation(async (space_id: string, input: object) => ({
    id: "made",
    space_id,
    ...input,
  }));
  open();
  await screen.findByText("Fix the header");
  goTo("Projects", 0);
  fireEvent.click((await screen.findAllByRole("button", { name: "New project" })).at(-1)!);
  const dialog = within(await screen.findByRole("dialog", { name: "New project" }));
  fireEvent.change(dialog.getByRole("textbox", { name: "Project name" }), {
    target: { value: "Spring launch" },
  });
  fireEvent.click(dialog.getByRole("button", { name: "Add milestone" }));
  const name = dialog.getByRole("textbox", { name: "Milestone name" });
  for (const value of ["Beta", "Public"]) {
    fireEvent.change(name, { target: { value } });
    fireEvent.keyDown(name, { key: "Enter" });
  }
  fireEvent.click(dialog.getByRole("button", { name: "Create project" }));
  await waitFor(() =>
    expect(server.createProject).toHaveBeenCalledWith(
      "studio",
      expect.objectContaining({
        name: "Spring launch",
        milestones: [
          { name: "Beta", description: "" },
          { name: "Public", description: "" },
        ],
      }),
    ),
  );
});

it("ties, copies and stars the task at hand from the keyboard", async () => {
  const writeText = vi.fn(async (_: string) => {});
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
  server.addRelation.mockResolvedValue({});
  await openAll();
  press("j");
  press(">", { code: "Period", metaKey: true, shiftKey: true });
  await waitFor(() => expect(writeText).toHaveBeenCalledOnce());
  const [[branch]] = writeText.mock.calls as [[string]];
  const at = held().find((item) => branch.startsWith(item.id))!;
  expect(branch).toMatch(/^web-\d-[a-z-]+$/);
  press("ƒ", { code: "KeyF", altKey: true });
  expect(server.setFavorites).toHaveBeenCalledWith("studio", [{ kind: "task", target_id: at.id }]);
  press("m");
  press("b");
  const other = at.id === "web-1" ? "Write the launch post" : "Fix the header";
  fireEvent.click(await screen.findByRole("option", { name: new RegExp(other) }));
  await waitFor(() =>
    expect(server.addRelation).toHaveBeenCalledWith(
      "studio",
      at.id,
      held().find((item) => item.title === other)!.id,
      "blocked_by",
    ),
  );
  vi.unstubAllGlobals();
});

it("goes to the next cycle, and shows the keys of the places in the sidebar", async () => {
  server.setups = [setup({ triage: false, cycle_weeks: 2 })];
  server.cycles = [
    { id: "now", number: 1, starts_on: "2000-01-01", ends_on: "2098-12-31" },
    { id: "soon", number: 2, starts_on: "2099-01-01", ends_on: "2099-01-14" },
  ].map((cycle) => ({ ...cycle, team_id: "site" }) as TeamCycle);
  open("/tasks?team=site");
  await screen.findByText("Write the launch post");
  press("g");
  press("w");
  expect((await screen.findAllByText("Cycle 2")).length).toBeGreaterThan(0);
  fireEvent.pointerMove(sidebar().getByRole("button", { name: /^Inbox/ }), {
    pointerType: "mouse",
  });
  expect((await screen.findByRole("tooltip")).textContent).toBe("Go to InboxG then I");
});
