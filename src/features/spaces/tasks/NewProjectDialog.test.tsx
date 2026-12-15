import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { LinkRepositoryDialog, NewProjectDialog } from "./NewProjectDialog";
import { useProjectRepositoryStore } from "./project_repository_store";
import type { SpaceProject } from "./task_types";

const api = vi.hoisted(() => ({
  updateProject: vi.fn(),
  createProject: vi.fn(),
  pickPaths: vi.fn(),
  remoteInfo: vi.fn(),
  cache: vi.fn(),
}));
vi.mock("./tasks_api", () => ({ tasksAPI: api }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: api.pickPaths }));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/spaces/list/apply_realtime_event", () => ({ spaceTaskEvent: "task" }));
vi.mock("@/features/spaces/api/space_resource", () => ({
  peekSpaceResource: () => [project],
  setSpaceResource: api.cache,
}));

const project = { id: "app", name: "App", can_manage: true, revision: 3 } as SpaceProject;
function openPanel(overrides: Partial<SpaceProject> = {}) {
  const onLinked = vi.fn();
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <LinkRepositoryDialog
        spaceId="space"
        project={{ ...project, ...overrides }}
        onLinked={onLinked}
        onClose={onClose}
      />
    </TooltipProvider>,
  );
  return { onLinked, onClose };
}

beforeEach(() => {
  vi.clearAllMocks();
  api.updateProject.mockImplementation(async (_space, _id, patch) => ({
    ...project,
    ...patch,
    revision: 4,
  }));
  api.pickPaths.mockResolvedValue(["/work/app/sub"]);
  api.remoteInfo.mockResolvedValue({
    root: "/work/app",
    url: "git@github.com:demo/app.git",
    defaultBranch: "dev",
  });
});
afterEach(() => {
  cleanup();
  useProjectRepositoryStore.getState().clearCheckout(project.id);
});

it("filters sources by keyboard and links GitHub to this project without creating one", async () => {
  const { onLinked } = openPanel();
  expect(screen.queryByText("New project")).toBeNull();
  const search = screen.getByLabelText("Search repository sources");
  fireEvent.change(search, { target: { value: "github" } });
  fireEvent.keyDown(search, { key: "Enter" });
  expect(screen.queryByText(/Project name/)).toBeNull();
  const input = screen.getByRole("textbox", { name: "GitHub repository" });
  fireEvent.change(input, { target: { value: "demo/app" } });
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(onLinked).toHaveBeenCalledOnce());
  expect(api.updateProject).toHaveBeenCalledWith("space", "app", {
    repository_url: "https://github.com/demo/app.git",
    repository_default_branch: "",
  });
  expect(api.cache).toHaveBeenCalledWith("tasks:projects:space", [
    expect.objectContaining({ id: "app", repository_url: "https://github.com/demo/app.git" }),
  ]);
  expect(api.createProject).not.toHaveBeenCalled();
});

it("confirms a local folder before storing the checkout and its branch", async () => {
  const { onLinked } = openPanel();
  fireEvent.click(screen.getByText("Local folder"));
  await screen.findByText("/work/app");
  expect(api.updateProject).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Link repository" }));
  await waitFor(() => expect(onLinked).toHaveBeenCalledOnce());
  expect(api.updateProject).toHaveBeenCalledWith("space", "app", {
    repository_url: "git@github.com:demo/app.git",
    repository_default_branch: "dev",
  });
  expect(useProjectRepositoryStore.getState().byProjectId.app).toBe("/work/app");
});

it("does not carry a local branch or checkout into a different Git URL", async () => {
  useProjectRepositoryStore.getState().setCheckout("app", "/old");
  const { onLinked } = openPanel({ repository_url: "https://example.org/old.git" });
  fireEvent.click(screen.getByText("Local folder"));
  await screen.findByText("/work/app");
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  fireEvent.click(screen.getByText("Git URL"));
  fireEvent.change(screen.getByRole("textbox", { name: "Git URL" }), {
    target: { value: "https://example.org/new.git" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Link repository" }));
  await waitFor(() => expect(onLinked).toHaveBeenCalledOnce());
  expect(api.updateProject).toHaveBeenCalledWith("space", "app", {
    repository_url: "https://example.org/new.git",
    repository_default_branch: "",
  });
  expect(useProjectRepositoryStore.getState().byProjectId.app).toBeUndefined();
});

it("keeps linking unavailable without management rights", () => {
  openPanel({ can_manage: false });
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("still allows making a blank project from the original dialog", () => {
  render(
    <TooltipProvider>
      <NewProjectDialog spaceId="space" guided={false} onClose={vi.fn()} onCreated={vi.fn()} />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("option", { name: /New project/ }));
  expect(screen.getByRole("button", { name: "Create project" })).toBeTruthy();
});
