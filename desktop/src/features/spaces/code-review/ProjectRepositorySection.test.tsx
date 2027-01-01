import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ProjectRepositorySection } from "./ProjectRepositorySection";
import { pickPaths } from "@shared/lib/filePick";
import { followProjectCheckouts, useProjectRepositoryStore } from "./projectRepositoryStore";
import { saveProjectRepository } from "@features/spaces/tasks/useTasks";
import type { SpaceTeam } from "@misty/core/tasks/taskTypes";

const api = vi.hoisted(() => ({
  clone: vi.fn(),
  readMistyJson: vi.fn(),
  runMistyJsonScript: vi.fn(),
}));
vi.mock("@features/agents/projectRepository", () => ({
  repositoryForgeAPI: api,
  skillsAndProjectAPI: api,
}));
vi.mock("@features/spaces/tasks/NewTeamDialog", () => ({ LinkRepositoryDialog: () => null }));
vi.mock("@features/spaces/tasks/useTasks", () => ({ saveProjectRepository: vi.fn() }));
vi.mock("@shared/lib/filePick", () => ({ pickPaths: vi.fn() }));

afterEach(() => {
  cleanup();
  useProjectRepositoryStore.setState({ byProjectId: {} });
  vi.resetAllMocks();
});
it("never offers the old checkout's scripts while the next manifest loads", async () => {
  const team = { id: "p", name: "Team" } as SpaceTeam;
  let showScripts!: (config: { scripts: Record<string, string> }) => void;
  api.readMistyJson.mockResolvedValueOnce({ scripts: { setup: "old setup" } }).mockReturnValueOnce(
    new Promise((resolve) => {
      showScripts = resolve;
    }),
  );
  useProjectRepositoryStore.setState({ byProjectId: { p: "/old" } });
  render(<ProjectRepositorySection spaceId="space" team={team} manage={false} />);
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
  const owner = followProjectCheckouts(() => ({ account: "a", spaceId: "s", profile }));
  try {
    const team = {
      id: "p",
      repository_url: "https://github.com/example/project",
    } as SpaceTeam;
    let resolveFolder!: (paths: string[]) => void;
    const folder = new Promise<string[]>((done) => {
      resolveFolder = done;
    });
    vi.mocked(pickPaths).mockReturnValueOnce(folder);
    render(<ProjectRepositorySection spaceId="s" team={team} manage={false} />);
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
} as SpaceTeam;
it("asks before unlinking the shared repository, sends the reviewed revision and preserves replacement checkouts", async () => {
  let done!: () => void;
  vi.mocked(saveProjectRepository).mockReturnValueOnce(
    new Promise<void>((resolve) => {
      done = resolve;
    }),
  );
  api.readMistyJson.mockResolvedValue(null);
  useProjectRepositoryStore.setState({ byProjectId: { p: "/old" } });
  render(<ProjectRepositorySection spaceId="space" team={linked} manage />);
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  expect(screen.getByRole("alertdialog").textContent).toContain("Everyone in this team");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(saveProjectRepository).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  expect(saveProjectRepository).toHaveBeenCalledExactlyOnceWith("space", "p", "", "", 7);
  act(() => useProjectRepositoryStore.setState({ byProjectId: { p: "/new" } }));
  await act(async () => done());
  expect(useProjectRepositoryStore.getState().byProjectId.p).toBe("/new");
});
it("drops an obsolete unlink prompt and keeps the checkout after a revision conflict", async () => {
  api.readMistyJson.mockResolvedValue(null);
  useProjectRepositoryStore.setState({ byProjectId: { p: "/old" } });
  const view = render(<ProjectRepositorySection spaceId="space" team={linked} manage />);
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  view.rerender(
    <ProjectRepositorySection spaceId="space" team={{ ...linked, revision: 8 }} manage />,
  );
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(saveProjectRepository).not.toHaveBeenCalled();
  vi.mocked(saveProjectRepository).mockRejectedValueOnce(Error("conflict"));
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  fireEvent.click(screen.getByRole("button", { name: "Unlink" }));
  expect((await screen.findByRole("alert")).textContent).toContain("Refresh the team");
  expect(useProjectRepositoryStore.getState().byProjectId.p).toBe("/old");
});
