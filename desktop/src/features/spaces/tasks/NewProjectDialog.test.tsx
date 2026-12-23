import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { LinkRepositoryDialog, NewProjectDialog } from "./NewProjectDialog";
import { useProjectRepositoryStore } from "./project_repository_store";
import type { SpaceProject } from "@misty/work/tasks/task_types";

const api = vi.hoisted(() => ({
  updateProject: vi.fn(),
  createProject: vi.fn(),
  pickPaths: vi.fn(),
  remoteInfo: vi.fn(),
  cache: vi.fn(),
}));
vi.mock("./tasks_api", () => ({ tasksAPI: api }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: api.pickPaths }));
vi.mock("./project_ports", () => ({ projectRepositoryPort: { maybe: () => api, get: () => api } }));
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

it("keeps the source selection and Enter hint with keyboard focus", async () => {
  openPanel();
  const folder = screen.getByRole("option", { name: /Local folder/ });
  const url = screen.getByRole("option", { name: /Git URL/ });
  folder.focus();
  fireEvent.keyDown(folder, { key: "ArrowDown" });
  expect(document.activeElement).toBe(url);
  expect(url.getAttribute("aria-selected")).toBe("true");
  expect(url.textContent).toContain("⏎");
  fireEvent.keyDown(url, { key: "ArrowUp" });
  expect(document.activeElement).toBe(folder);
  expect(api.pickPaths).not.toHaveBeenCalled();
});

it("keeps credentials and query tokens outside project writes", () => {
  openPanel();
  fireEvent.click(screen.getByText("Git URL"));
  const url = screen.getByRole("textbox", { name: "Git URL" });
  for (const value of [
    "https://alice:secret@example.org/owner/repo",
    "https://example.org/repo?token=secret",
    "ssh://git:secret@example.org/owner/repo",
  ]) {
    fireEvent.change(url, { target: { value } });
    fireEvent.keyDown(url, { key: "Enter" });
    expect(api.updateProject).not.toHaveBeenCalled();
    expect(screen.getByText(/without credentials/)).toBeTruthy();
  }
});

it("forgets a previous selection if a replacement folder has an unsafe remote", async () => {
  openPanel();
  fireEvent.click(screen.getByText("Local folder"));
  await screen.findByText("/work/app");
  api.remoteInfo.mockResolvedValueOnce({
    root: "/other",
    url: "https://alice:secret@example.org/app",
    defaultBranch: "main",
  });
  fireEvent.click(screen.getByRole("button", { name: "Change" }));
  await screen.findByText(/without embedded credentials/);
  expect(screen.queryByText("/work/app")).toBeNull();
  expect(screen.getByRole("button", { name: "Link repository" }).hasAttribute("disabled")).toBe(
    true,
  );
  expect(api.updateProject).not.toHaveBeenCalled();
});
