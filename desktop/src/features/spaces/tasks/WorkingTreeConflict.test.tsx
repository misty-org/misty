import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { WorkingTreeConflict } from "./WorkingTreeConflict";

const workingDiff = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: { workingDiff } }));

afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
const snapshot = { refLabel: "unstaged", patch: "", files: [] };
const text = (value: string) => ({
  kind: "text" as const,
  truncated: false,
  text: ["<<<<<<< HEAD", value, "=======", "other", ">>>>>>> next"].join("\n"),
});

it("never falls back to a project diff read if the workspace account is unavailable", async () => {
  const readFile = vi.fn();
  render(
    <WorkingTreeConflict checkout="/root" path="a" unstaged snapshot={snapshot} readFile={readFile}>
      Diff
    </WorkingTreeConflict>,
  );
  expect(await screen.findByText(/saved file is unavailable/)).toBeTruthy();
  expect(readFile).not.toHaveBeenCalled();
  expect(workingDiff).not.toHaveBeenCalled();
});

it("does not retain stale contents for another path, account or root sharing the same snapshot", async () => {
  let complete!: (value: ReturnType<typeof text>) => void;
  const readFile = vi
    .fn()
    .mockResolvedValueOnce(text("initial"))
    .mockReturnValueOnce(
      new Promise((resolve) => {
        complete = resolve;
      }),
    )
    .mockResolvedValueOnce(text("switched"))
    .mockRejectedValueOnce(new Error("private details"));
  const review = (path: string, account: string, checkout: string) => (
    <WorkingTreeConflict
      checkout={checkout}
      account={account}
      path={path}
      unstaged
      readFile={readFile}
      snapshot={snapshot}
    >
      Diff
    </WorkingTreeConflict>
  );
  const panel = render(review("a", "one", "/root"));
  expect(await screen.findByText("initial")).toBeTruthy();
  panel.rerender(review("b", "one", "/root"));
  expect(screen.queryByText("initial")).toBeNull();
  panel.rerender(review("b", "two", "/root"));
  expect(await screen.findByText("switched")).toBeTruthy();
  await act(async () => complete(text("late")));
  expect(screen.queryByText("late")).toBeNull();
  panel.rerender(review("b", "two", "/other"));
  expect(screen.queryByText("switched")).toBeNull();
  expect(await screen.findByText(/saved file is unavailable/)).toBeTruthy();
  expect(screen.queryByText("private details")).toBeNull();
  expect(workingDiff).not.toHaveBeenCalled();
});

it("requests a two-way diff on demand in the unstaged scope and uses only the exact path", async () => {
  workingDiff.mockResolvedValue({
    files: [
      { path: "other", patch: "@@ -1 +1,4 @@\n+<<<<<<< HEAD\n+private\n+=======\n+>>>>>>> other" },
      { path: "mine", patch: "@@ -1 +1,4 @@\n+<<<<<<< HEAD\n+chosen\n+=======\n+>>>>>>> other" },
    ],
  });
  render(
    <WorkingTreeConflict checkout="/project" path="mine" unstaged snapshot={snapshot}>
      Diff
    </WorkingTreeConflict>,
  );
  expect(await screen.findByText("chosen")).toBeTruthy();
  expect(screen.queryByText("private")).toBeNull();
  expect(workingDiff).toHaveBeenCalledExactlyOnceWith("/project", "all");
});
