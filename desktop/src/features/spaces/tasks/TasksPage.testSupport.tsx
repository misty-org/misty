import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, vi } from "vitest";
import { Button, TooltipProvider } from "@misty-ui/desktop";
import type { CalendarPageProps } from "@features/calendar";
import type { Space } from "@features/spaces/api/dto/core";
import { useSpacesStore } from "@features/spaces/list/useSpacesStore";
import type { SavedView, SpaceProject } from "@misty/core/tasks/projectTypes";
import type { SpaceTeam, SpaceTask, TaskChange } from "@misty/core/tasks/taskTypes";
import { TasksPage, type TasksPageProps } from "./TasksPage";
import { setTasksSidebarHost } from "./tasksSidebarHost";

/** A Tasks page over a made-up server, for its tests. */
const server = vi.hoisted(() => ({
  tasks: [] as unknown[],
  cycles: [] as unknown[],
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
  createProject: vi.fn(),
  addRelation: vi.fn(),
  readInbox: vi.fn(async () => {}),
  clearInbox: vi.fn(async () => {}),
  updateTask: vi.fn(),
  planTask: vi.fn(),
}));
vi.mock("./tasksApi", () => ({
  tasksAPI: {
    teams: async (spaceId: string) => ({
      teams: teams.filter((item) => item.space_id === spaceId),
    }),
    setups: async () => ({ setups: server.setups }),
    projects: async () => ({ projects: [pricing] }),
    project: async () => ({ project: { ...pricing, description: "" }, updates: [] }),
    cycles: async () => ({ cycles: server.cycles }),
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
    createProject: server.createProject,
    addRelation: server.addRelation,
    readInbox: server.readInbox,
    clearInbox: server.clearInbox,
    updateTask: server.updateTask,
  },
}));
vi.mock("@features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
// Every test reads its own lists, not the ones another test left behind.
vi.mock("@api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => `account-${server.account}`,
}));
vi.mock("@features/calendar", () => ({
  planTask: server.planTask,
  CalendarPage: ({ toolbar, tasks, onPlaceTask, onPlanTask, onDone }: CalendarPageProps) => (
    <div>
      {toolbar}
      <ul aria-label="Calendar">
        {tasks.map((task) => (
          <li key={task.id}>
            {`${task.key} ${task.due ?? "no day"} ${task.mine ? "mine" : "theirs"}`}
            <Button
              onClick={() => {
                void onPlaceTask(task.id, { due: "2027-01-02" });
                onDone(`Moved ${task.key}`, () => onPlaceTask(task.id, { due: task.due! }));
              }}
            >{`Move ${task.key}`}</Button>
            <Button onClick={() => onPlanTask(task.id)}>{`Plan ${task.key}`}</Button>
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
export const pricing = {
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
export const task = (id: string, title: string, more: Partial<SpaceTask> = {}): SpaceTask => ({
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
export const held = () => server.tasks as SpaceTask[];
const studio = { id: "studio", name: "Studio", role: "owner" } as Space;
const family = { id: "family", name: "Family", role: "owner" } as Space;

function Address() {
  const { pathname, search } = useLocation();
  return <output aria-label="Address">{pathname + search}</output>;
}
/** Holds the page's places, as the window's sidebar does. */
function Sidebar() {
  return <div ref={setTasksSidebarHost} />;
}
export const open = (at = "/tasks", props: Partial<TasksPageProps> = {}) =>
  render(
    <MemoryRouter initialEntries={[at]}>
      <TooltipProvider>
        <Sidebar />
        <TasksPage space={studio} {...props} />
        <Address />
      </TooltipProvider>
    </MemoryRouter>,
  );
export const view = (name: string) => screen.getByRole("radio", { name });
export const press = (key: string, more: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.body, { key, ...more });
export const sidebar = () => within(screen.getByRole("navigation", { name: "Tasks" }));
export const goTo = (name: string | RegExp, at = 0) =>
  fireEvent.click(sidebar().getAllByRole("button", { name })[at]!);
/** Opens the page on every task of the Space, whoever they are for. */
export const openAll = async (props: Partial<TasksPageProps> = {}) => {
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
  server.cycles = [];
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

export { server };
