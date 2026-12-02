import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/features/agents/context-panel/files/files_store", () => ({
  useFilesStore: { getState: () => ({}) },
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: () => () => {},
}));

import { NoticeViewport } from "@misty/ui";
import { ChangesPanelHeader } from "./ChangesPanelHeader";
import { useGitStore } from "./store";

const git = {
  refresh: vi.fn(),
  pull: vi.fn(),
  push: vi.fn(),
  checkout: vi.fn(),
  createBranch: vi.fn(),
  loadBranches: vi.fn(),
};

const branches = [
  { name: "main", isRemote: false },
  { name: "feature/login", isRemote: false },
  { name: "origin/release", isRemote: true },
];

function view(props: Partial<Parameters<typeof ChangesPanelHeader>[0]> = {}) {
  const run = vi.fn((_key: string, action: () => Promise<unknown>) => void action());
  const onDismissError = vi.fn();
  const result = render(
    <>
      <ChangesPanelHeader
        workspacePath="/repo"
        notRepo={false}
        branch="main"
        ahead={2}
        behind={1}
        branches={branches}
        pending={{}}
        error={null}
        run={run}
        onDismissError={onDismissError}
        {...props}
      />
      <NoticeViewport />
    </>,
  );
  return { run, onDismissError, ...result };
}

const openBranches = () => fireEvent.click(screen.getByRole("button", { name: /Branch/ }));

beforeEach(() => {
  for (const fn of Object.values(git)) fn.mockReset().mockResolvedValue(undefined);
  useGitStore.setState(git as never);
});
afterEach(cleanup);

describe("ChangesPanelHeader", () => {
  it("shows nothing outside a repository it doesn't follow", () => {
    const { container } = view({ notRepo: true });
    expect(container.textContent).toBe("");
  });

  it("refreshes, pulls and pushes, and says how far the branch is from its remote", () => {
    const { run } = view();
    expect(screen.getByLabelText("2 commits ahead, 1 behind")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    fireEvent.click(screen.getByRole("button", { name: "Pull" }));
    fireEvent.click(screen.getByRole("button", { name: "Push" }));
    expect(run.mock.calls.map(([key]) => key)).toEqual(["refresh", "pull", "push"]);
    expect(git.refresh).toHaveBeenCalledWith("/repo", true);
    expect(git.pull).toHaveBeenCalledWith("/repo");
    expect(git.push).toHaveBeenCalledWith("/repo");
  });

  it("switches between list and tree", () => {
    const onToggleViewMode = vi.fn();
    view({ viewMode: "tree", onToggleViewMode });
    fireEvent.click(screen.getByRole("button", { name: "View as list" }));
    expect(onToggleViewMode).toHaveBeenCalled();
  });

  it("searches the branches and checks one out", async () => {
    view();
    openBranches();
    expect(git.loadBranches).toHaveBeenCalledWith("/repo");
    const options = await screen.findAllByRole("option");
    expect(options).toHaveLength(3);
    expect(options[0]!.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Remote")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Search branches"), { target: { value: "LOGIN" } });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    fireEvent.click(screen.getByRole("option", { name: /feature\/login/ }));
    expect(git.checkout).toHaveBeenCalledWith("/repo", "feature/login");
  });

  it("says when no branch matches, waits while branches load, and leaves the current one alone", async () => {
    const { rerender, run } = view();
    openBranches();
    fireEvent.change(await screen.findByLabelText("Search branches"), { target: { value: "zzz" } });
    expect(screen.getByText("No matching branches")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Search branches"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("option", { name: /^main/ }));
    expect(run).not.toHaveBeenCalled();
    rerender(
      <ChangesPanelHeader
        workspacePath="/repo"
        notRepo={false}
        branch="main"
        ahead={undefined}
        behind={undefined}
        branches={undefined}
        pending={{}}
        error={null}
        run={run}
        onDismissError={vi.fn()}
      />,
    );
    openBranches();
    expect(await screen.findByRole("status", { name: "Branches" })).toBeTruthy();
  });

  it("makes a new branch, or cancels", async () => {
    view();
    openBranches();
    fireEvent.click(await screen.findByText("New branch"));
    const name = screen.getByLabelText("Branch name");
    expect((screen.getByRole("button", { name: "Create" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
    fireEvent.change(name, { target: { value: " fix/header " } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await vi.waitFor(() => expect(git.createBranch).toHaveBeenCalledWith("/repo", "fix/header"));
    await vi.waitFor(() => expect(screen.queryByLabelText("Branch name")).toBeNull());
    openBranches();
    fireEvent.click(await screen.findByText("New branch"));
    fireEvent.keyDown(screen.getByLabelText("Branch name"), { key: "Escape" });
    expect(screen.queryByLabelText("Branch name")).toBeNull();
  });

  it("names the repository it follows from a folder that isn't one, and shows errors", async () => {
    view({ notRepo: true, followedRepoPath: "/work/site", error: "Push was rejected" });
    expect(screen.getByText("site")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Push" })).toBeNull();
    expect(await screen.findByText("Push was rejected")).toBeTruthy();
  });
});
