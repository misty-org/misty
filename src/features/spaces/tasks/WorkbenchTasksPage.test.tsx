import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { WorkbenchTasksPage } from "./WorkbenchTasksPage";
const open = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: open }));
vi.mock("@/features/spaces/roles/use_space_roles", () => ({ useSpaceCan: () => true }));
vi.mock("./project_repository_store", () => ({ useProjectRepositoryStore: () => ({}) }));
vi.mock("./ProjectRepositoryViews", () => ({
  ProjectRepositoryViews: ({
    surface,
    project,
  }: {
    surface: string;
    project: { name: string };
  }) => <div>{project.name + " " + surface}</div>,
}));
vi.mock("./use_tasks", () => ({
  useTasksData: () => {
    const task = {
      id: "one",
      space_id: "team",
      project_id: "a",
      title: "Local item",
      key: "A-1",
      status: "todo",
      priority: "high",
      updated_at: "2026-12-05T14:00:00Z",
    };
    return {
      tasksReady: true,
      projectsReady: true,
      projects: [
        { id: "a", space_id: "team", name: "Alpha", repository_url: "https://example.test/alpha" },
        { id: "x", space_id: "other", name: "Foreign" },
      ],
      tasks: [
        task,
        { ...task, id: "two", title: "Hidden", space_id: "other" },
        { ...task, id: "three", title: "Hidden", project_id: "x" },
      ],
      retry: vi.fn(),
    };
  },
}));
afterEach(() => {
  cleanup();
  open.mockClear();
});
it("limits tasks to the active Space and opens the real project forms in a separate tab", () => {
  render(<WorkbenchTasksPage spaceId="team" />);
  expect(screen.queryByText("Hidden")).toBeNull();
  fireEvent.click(screen.getByText("Local item"));
  expect(open).toHaveBeenCalledWith("/spaces/team/tasks?task=one", false);
  fireEvent.click(screen.getByRole("button", { name: "New task" }));
  expect(open).toHaveBeenCalledWith("/spaces/team/tasks?project=a&newTask=1", false);
});
it("keeps the repository selector and provider views scoped to this project", () => {
  render(<WorkbenchTasksPage spaceId="team" />);
  fireEvent.click(screen.getByText("Issues"));
  expect(screen.getByText("Alpha issues")).toBeTruthy();
  fireEvent.click(screen.getByText("Pull requests"));
  expect(screen.getByText("Alpha prs")).toBeTruthy();
});

it("offers a workspace action only for tasks in this Space while preserving the task link", () => {
  const action = vi.fn();
  const workspaceFor = vi.fn(() => ({ attached: false, onClick: action }));
  const { rerender } = render(<WorkbenchTasksPage spaceId="team" workspaceFor={workspaceFor} />);
  expect(workspaceFor).toHaveBeenCalledExactlyOnceWith({
    id: "one",
    key: "A-1",
    title: "Local item",
    projectId: "a",
  });
  fireEvent.click(screen.getByRole("button", { name: "Start workspace from Local item" }));
  expect(action).toHaveBeenCalledOnce();
  expect(open).not.toHaveBeenCalled();
  rerender(
    <WorkbenchTasksPage
      spaceId="team"
      workspaceFor={() => ({ attached: true, onClick: action })}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Resume workspace for Local item" }));
  expect(action).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByText("Local item"));
  expect(open).toHaveBeenCalledWith("/spaces/team/tasks?task=one", false);
});

it("keeps the desktop tracker reachable through More when the Tasks header is narrow", async () => {
  const external = vi.fn();
  const original = HTMLElement.prototype.getBoundingClientRect;
  const metric = vi
    .spyOn(HTMLElement.prototype, "getBoundingClientRect")
    .mockImplementation(function (this: HTMLElement) {
      const rect = original.call(this);
      if (this.getAttribute("aria-label") === "Task actions") return { ...rect, width: 62 };
      const key = this.getAttribute("data-measure");
      return key ? { ...rect, width: key.endsWith(":full") ? 152 : 36 } : rect;
    });
  try {
    render(<WorkbenchTasksPage spaceId="team" onExternalIssues={external} />);
    fireEvent.keyDown(screen.getByRole("button", { name: "More" }), { key: "Enter" });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Linear and Jira issues" }));
    expect(external).toHaveBeenCalledOnce();
    expect(open).not.toHaveBeenCalled();
  } finally {
    metric.mockRestore();
  }
});
