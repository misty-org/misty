import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { LinkRepositoryDialog, NewTeamDialog } from "./NewTeamDialog";
import { useProjectRepositoryStore } from "@/features/spaces/code-review/project_repository_store";
import type { SpaceTeam } from "@misty/work/tasks/task_types";

const api = vi.hoisted(() => ({
  updateTeam: vi.fn(),
  createTeam: vi.fn(),
  pickPaths: vi.fn(),
  remoteInfo: vi.fn(),
  cache: vi.fn(),
}));
vi.mock("./tasks_api", () => ({ tasksAPI: api }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: api.pickPaths }));
vi.mock("@/features/spaces/code-review/project_ports", () => ({
  projectRepositoryPort: { maybe: () => api, get: () => api },
}));
vi.mock("@/features/spaces/list/apply_realtime_event", () => ({ spaceTaskEvent: "task" }));
vi.mock("@/features/spaces/api/space_resource", () => ({
  peekSpaceResource: () => [team],
  setSpaceResource: api.cache,
}));

const team = { id: "app", name: "App", can_manage: true, revision: 3 } as SpaceTeam;
function openPanel(overrides: Partial<SpaceTeam> = {}) {
  const onLinked = vi.fn();
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <LinkRepositoryDialog
        spaceId="space"
        team={{ ...team, ...overrides }}
        onLinked={onLinked}
        onClose={onClose}
      />
    </TooltipProvider>,
  );
  return { onLinked, onClose };
}

beforeEach(() => {
  vi.clearAllMocks();
  api.updateTeam.mockImplementation(async (_space, _id, patch) => ({
    ...team,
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
  useProjectRepositoryStore.getState().clearCheckout(team.id);
});

it("filters sources by keyboard and links GitHub to this team without creating one", async () => {
  const { onLinked } = openPanel();
  expect(screen.queryByText("New team")).toBeNull();
  const search = screen.getByLabelText("Search repository sources");
  fireEvent.change(search, { target: { value: "github" } });
  fireEvent.keyDown(search, { key: "Enter" });
  expect(screen.queryByText(/Team name/)).toBeNull();
  const input = screen.getByRole("textbox", { name: "GitHub repository" });
  fireEvent.change(input, { target: { value: "demo/app" } });
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(onLinked).toHaveBeenCalledOnce());
  expect(api.updateTeam).toHaveBeenCalledWith("space", "app", {
    repository_url: "https://github.com/demo/app.git",
    repository_default_branch: "",
  });
  expect(api.cache).toHaveBeenCalledWith("tasks:teams:space", [
    expect.objectContaining({ id: "app", repository_url: "https://github.com/demo/app.git" }),
  ]);
  expect(api.createTeam).not.toHaveBeenCalled();
});

it("confirms a local folder before storing the checkout and its branch", async () => {
  const { onLinked } = openPanel();
  fireEvent.click(screen.getByText("Local folder"));
  await screen.findByText("/work/app");
  expect(api.updateTeam).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Link" }));
  await waitFor(() => expect(onLinked).toHaveBeenCalledOnce());
  expect(api.updateTeam).toHaveBeenCalledWith("space", "app", {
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
  fireEvent.click(screen.getByRole("button", { name: "Link" }));
  await waitFor(() => expect(onLinked).toHaveBeenCalledOnce());
  expect(api.updateTeam).toHaveBeenCalledWith("space", "app", {
    repository_url: "https://example.org/new.git",
    repository_default_branch: "",
  });
  expect(useProjectRepositoryStore.getState().byProjectId.app).toBeUndefined();
});

it("keeps linking unavailable without management rights", () => {
  openPanel({ can_manage: false });
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("still allows making a blank team from the original dialog", () => {
  render(
    <TooltipProvider>
      <NewTeamDialog spaceId="space" onClose={vi.fn()} onCreated={vi.fn()} />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("option", { name: /New team/ }));
  expect(screen.getByRole("button", { name: "Create" })).toBeTruthy();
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

it("keeps credentials and query tokens outside team writes", () => {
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
    expect(api.updateTeam).not.toHaveBeenCalled();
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
  expect(screen.getByRole("button", { name: "Link" }).hasAttribute("disabled")).toBe(true);
  expect(api.updateTeam).not.toHaveBeenCalled();
});
