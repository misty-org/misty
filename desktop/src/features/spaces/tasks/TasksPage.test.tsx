import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { CalendarPageProps } from "@/features/calendar";
import type { Space } from "@/features/spaces/api/dto/core";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import type { InboxItem, SavedView, SpaceProject } from "@misty/work/tasks/project_types";
import type { SpaceTeam, SpaceTask, TaskChange, TeamSetup } from "@misty/work/tasks/task_types";
import { TasksPage, type TasksPageProps } from "./TasksPage";

const server = vi.hoisted(() => ({
  tasks: [] as unknown[],
  setups: [] as unknown[],
  inbox: [] as unknown[],
  views: [] as unknown[],
  account: 0,
  createView: vi.fn(),
  setFavorites: vi.fn(async () => {}),
  updateInboxItem: vi.fn(async () => {}),
  deleteInboxItem: vi.fn(async () => {}),
  restoreInbox: vi.fn(async () => {}),
  createTask: vi.fn(),
  updateTask: vi.fn(),
  planTask: vi.fn(),
}));
vi.mock("./tasks_api", () => ({
  tasksAPI: {
    teams: async (spaceId: string) => ({
      teams: teams.filter((item) => item.space_id === spaceId),
    }),
    setups: async () => ({ setups: server.setups }),
    projects: async () => ({ projects: [pricing] }),
    project: async () => ({ project: { ...pricing, description: "" }, updates: [] }),
    cycles: async () => ({ cycles: [] }),
    views: async () => ({ views: server.views }),
    favorites: async () => ({ favorites: [] }),
    inbox: async () => ({ items: server.inbox }),
    subscriptions: async () => ({ task_ids: [] }),
    taskResources: async () => ({ resources: [] }),
    projectUpdates: async () => ({ updates: [] }),
    createView: server.createView,
    setFavorites: server.setFavorites,
    updateInboxItem: server.updateInboxItem,
    deleteInboxItem: server.deleteInboxItem,
    restoreInbox: server.restoreInbox,
    labels: async () => ({ labels: [] }),
    openTasks: async (spaceId: string) => ({
      tasks: held().filter((task) => task.space_id === spaceId),
    }),
    closedTasks: async () => ({ tasks: [] }),
    archivedTasks: async () => ({ tasks: [] }),
    task: async (_: string, id: string) => ({
      task: held().find((item) => item.id === id),
      comments: [],
      activity: [],
      links: [],
      relations: [],
      attachments: [],
      subtasks: [],
      ancestors: [],
      subscriber_ids: [],
    }),
    createTask: server.createTask,
    updateTask: server.updateTask,
  },
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
// Every test reads its own lists, not the ones another test left behind.
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => `account-${server.account}`,
}));
vi.mock("@/features/calendar", () => ({
  planTask: server.planTask,
  CalendarPage: ({ toolbar, tasks, onPlaceTask, onPlanTask, onDone }: CalendarPageProps) => (
    <div>
      {toolbar}
      <ul aria-label="Calendar">
        {tasks.map((task) => (
          <li key={task.id}>
            {`${task.key} ${task.due ?? "no day"} ${task.mine ? "mine" : "theirs"}`}
            <button
              onClick={() => {
                void onPlaceTask(task.id, { due: "2027-01-02" });
                onDone(`Moved ${task.key}`, () => onPlaceTask(task.id, { due: task.due! }));
              }}
            >{`Move ${task.key}`}</button>
            <button onClick={() => onPlanTask(task.id)}>{`Plan ${task.key}`}</button>
          </li>
        ))}
      </ul>
    </div>
  ),
}));

const teamOf = (id: string, space_id: string, name: string, role: SpaceTeam["role"] = "admin") =>
  ({
    id,
    space_id,
    name,
    role,
    key: name.slice(0, 3).toUpperCase(),
    can_manage: role === "admin",
  }) as SpaceTeam;
const teams = [
  teamOf("site", "studio", "Website"),
  teamOf("app", "studio", "Mobile"),
  teamOf("money", "studio", "Finance", ""),
  teamOf("trip", "family", "Holiday"),
];
const pricing = {
  id: "pricing",
  space_id: "studio",
  name: "One plan pricing",
  summary: "",
  icon: "",
  tone: 0,
  status: "in_progress",
  priority: "none",
  member_ids: [],
  team_ids: ["site"],
  position: 0,
  milestones: [],
  task_count: 1,
  started_count: 1,
  done_count: 0,
  can_manage: true,
  revision: 1,
  created_at: "2026-12-01T10:00:00Z",
  updated_at: "2026-12-01T10:00:00Z",
} as SpaceProject;
const task = (id: string, title: string, more: Partial<SpaceTask> = {}): SpaceTask => ({
  id,
  space_id: "studio",
  team_id: "site",
  number: 1,
  key: id.toUpperCase(),
  title,
  description: "",
  status: "todo",
  priority: "none",
  rank: id,
  fields: {},
  label_ids: [],
  subtask_count: 0,
  subtasks_done: 0,
  can_manage: true,
  revision: 1,
  created_at: "2026-12-01T10:00:00Z",
  updated_at: "2026-12-01T10:00:00Z",
  ...more,
});
const held = () => server.tasks as SpaceTask[];
const studio = { id: "studio", name: "Studio", role: "owner" } as Space;
const family = { id: "family", name: "Family", role: "owner" } as Space;

function Address() {
  const { pathname, search } = useLocation();
  return <output aria-label="Address">{pathname + search}</output>;
}
const open = (at = "/tasks", props: Partial<TasksPageProps> = {}) =>
  render(
    <MemoryRouter initialEntries={[at]}>
      <TooltipProvider>
        <TasksPage space={studio} {...props} />
        <Address />
      </TooltipProvider>
    </MemoryRouter>,
  );
const view = (name: string) => screen.getByRole("radio", { name });
const press = (key: string, more: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.body, { key, ...more });
const sidebar = () => within(screen.getByRole("navigation", { name: "Tasks" }));
const goTo = (name: string | RegExp, at = 0) =>
  fireEvent.click(sidebar().getAllByRole("button", { name })[at]!);
/** Opens the page on every task of the Space, whoever they are for. */
const openAll = async (props: Partial<TasksPageProps> = {}) => {
  open("/tasks", props);
  await screen.findByText("Fix the header");
  press("g");
  press("a");
  await screen.findByText("Write the launch post");
};

beforeEach(() => {
  localStorage.clear();
  server.account += 1;
  server.setups = [];
  server.views = [];
  server.inbox = [];
  server.tasks = [
    task("web-1", "Fix the header", {
      assignee_user_id: "me",
      due_on: "2026-12-28",
      status: "in_progress",
      project_id: "pricing",
    }),
    task("web-2", "Write the launch post", { priority: "high" }),
    task("web-3", "Someday", { status: "backlog" }),
    task("mob-1", "Swipe back", { team_id: "app" }),
    task("hol-1", "Book the train", { space_id: "family", team_id: "trip" }),
  ];
  server.updateTask.mockImplementation(async (_: string, id: string, change: TaskChange) => {
    const saved = held().find((item) => item.id === id)!;
    Object.assign(saved, change, { revision: saved.revision + 1 });
    return { ...saved };
  });
  server.createTask.mockImplementation(async (space_id: string, input: TaskChange) =>
    task("web-9", "", { space_id, ...input } as Partial<SpaceTask>),
  );
  server.createView.mockImplementation(async (space_id: string, input: Partial<SavedView>) => {
    const made = { id: "view-1", space_id, can_manage: true, revision: 1, position: 0, ...input };
    server.views = [made];
    return made;
  });
  useSpacesStore.setState({
    spaces: [studio, family],
    membersBySpace: {
      studio: [
        { user_id: "me", name: "Alex" },
        { user_id: "sam", name: "Sam" },
      ] as never,
    },
    loadMembers: vi.fn(async () => {}) as never,
  });
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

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
