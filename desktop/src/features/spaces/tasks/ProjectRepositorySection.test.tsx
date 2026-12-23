import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ProjectRepositorySection } from "./ProjectRepositorySection";
import { pickPaths } from "@/shared/lib/file_pick";
import { followProjectCheckouts, useProjectRepositoryStore } from "./project_repository_store";
import { saveProjectRepository } from "./use_tasks";
import type { SpaceProject } from "@misty/work/tasks/task_types";

const api = vi.hoisted(() => ({
  clone: vi.fn(),
  readMistyJson: vi.fn(),
  runMistyJsonScript: vi.fn(),
}));
vi.mock("./project_ports", () => ({ projectRepositoryPort: { maybe: () => api } }));
vi.mock("./NewProjectDialog", () => ({ LinkRepositoryDialog: () => null }));
vi.mock("./use_tasks", () => ({ saveProjectRepository: vi.fn() }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: vi.fn() }));

afterEach(() => {
  cleanup();
  useProjectRepositoryStore.setState({ byProjectId: {} });
  vi.resetAllMocks();
});
it("never offers the old checkout's scripts while the next manifest loads", async () => {
  const project = { id: "p", name: "Project" } as SpaceProject;
  let showScripts!: (config: { scripts: Record<string, string> }) => void;
  api.readMistyJson.mockResolvedValueOnce({ scripts: { setup: "old setup" } }).mockReturnValueOnce(
    new Promise((resolve) => {
      showScripts = resolve;
    }),
  );
  useProjectRepositoryStore.setState({ byProjectId: { p: "/old" } });
  render(<ProjectRepositorySection spaceId="space" project={project} manage={false} />);
  await screen.findByRole("button", { name: "Run setup script" });
  act(() => useProjectRepositoryStore.setState({ byProjectId: { p: "/next" } }));
  expect(screen.queryByRole("button", { name: "Run setup script" })).toBeNull();
  expect(api.runMistyJsonScript).not.toHaveBeenCalled();
  await act(async () => showScripts({ scripts: { dev: "new dev" } }));
  expect(api.runMistyJsonScript).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Unlink" })).toBeNull();
  const run = screen.getByRole("button", { name: "Run dev script" });
  fireEvent.click(run);
  expect(api.runMistyJsonScript).toHaveBeenCalledExactlyOnceWith("/next", "dev");
  await waitFor(() => expect(run.getAttribute("aria-busy")).toBe("false"));
});

it("does not clone into a folder picked before switching profiles", async () => {
  let profile = "work";
  const owner = followProjectCheckouts(() => ({ account: "a", spaceId: "s", profile }), vi.fn());
  try {
    const project = {
      id: "p",
      repository_url: "https://github.com/example/project",
    } as SpaceProject;
    let resolveFolder!: (paths: string[]) => void;
    const folder = new Promise<string[]>((done) => {
      resolveFolder = done;
    });
    vi.mocked(pickPaths).mockReturnValueOnce(folder);
    render(<ProjectRepositorySection spaceId="s" project={project} manage={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Clone" }));
    expect(pickPaths).toHaveBeenCalledOnce();
    profile = "personal";
    await act(async () => {
      owner.sync();
      resolveFolder(["/private"]);
    });
    expect(api.clone).not.toHaveBeenCalled();
    expect(useProjectRepositoryStore.getState().byProjectId).toEqual({});
  } finally {
    cleanup();
    owner.stop();
  }
});

const linked = {
  id: "p",
  name: "Misty",
  space_id: "space",
  repository_url: "https://github.com/example/project",
  revision: 7,
} as SpaceProject;
it("asks before unlinking the shared repository, sends the reviewed revision and preserves replacement checkouts", async () => {
  let done!: () => void;
  vi.mocked(saveProjectRepository).mockReturnValueOnce(
    new Promise<void>((resolve) => {
      done = resolve;
    }),
  );
  api.readMistyJson.mockResolvedValue(null);
  useProjectRepositoryStore.setState({ byProjectId: { p: "/old" } });
  render(<ProjectRepositorySection spaceId="space" project={linked} manage />);
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  expect(screen.getByRole("alertdialog").textContent).toContain("Everyone in this project");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(saveProjectRepository).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  fireEvent.click(screen.getByRole("button", { name: "Unlink repository" }));
  expect(saveProjectRepository).toHaveBeenCalledExactlyOnceWith("space", "p", "", "", 7);
  act(() => useProjectRepositoryStore.setState({ byProjectId: { p: "/new" } }));
  await act(async () => done());
  expect(useProjectRepositoryStore.getState().byProjectId.p).toBe("/new");
});
it("drops an obsolete unlink prompt and keeps the checkout after a revision conflict", async () => {
  api.readMistyJson.mockResolvedValue(null);
  useProjectRepositoryStore.setState({ byProjectId: { p: "/old" } });
  const view = render(<ProjectRepositorySection spaceId="space" project={linked} manage />);
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  view.rerender(
    <ProjectRepositorySection spaceId="space" project={{ ...linked, revision: 8 }} manage />,
  );
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(saveProjectRepository).not.toHaveBeenCalled();
  vi.mocked(saveProjectRepository).mockRejectedValueOnce(Error("conflict"));
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  fireEvent.click(screen.getByRole("button", { name: "Unlink repository" }));
  expect((await screen.findByRole("alert")).textContent).toContain("Refresh the project");
  expect(useProjectRepositoryStore.getState().byProjectId.p).toBe("/old");
});
