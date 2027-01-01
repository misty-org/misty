import { cleanup, fireEvent, render, screen, act } from "@testing-library/react";
import { afterEach, beforeEach, it, vi, expect } from "vitest";
import { FileGitChanges } from "./FileGitChanges";

const mocks = vi.hoisted(() => ({ diff: vi.fn(), source: undefined as unknown }));
vi.mock("@features/agents/projectRepository", () => ({
  repositoryForgeAPI: { workingDiff: mocks.diff },
}));
vi.mock("@features/settings/shortcuts", () => ({
  useShortcutHandler: vi.fn(),
  useShortcutLabel: () => "",
  shortcutBindingMatches: (_: string, e: KeyboardEvent) => e.key === "F6",
}));
vi.mock("./workspaceFileTarget", () => ({
  useFileTarget: Object.assign(() => mocks.source, { getState: () => ({ source: mocks.source }) }),
}));
const owner = {
  account: "local",
  scope: "window",
  viewId: "one",
  root: "/project",
  workspaceId: "test",
};
const button = () => screen.getByRole("button", { name: "Show Git changes" });
const patch = "diff --git a/readme b/readme\n--- a/readme\n+++ b/readme\n@@ -1 +1 @@\n-old\n+new";
beforeEach(() => {
  mocks.source = { ...owner, id: "test" };
  mocks.diff.mockResolvedValue({ files: [{ path: "readme", patch }] });
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

it("compares a saved file without losing or silently including unsaved text", async () => {
  render(<FileGitChanges owner={owner} path="readme" dirty />);
  fireEvent.click(button());
  expect(mocks.diff).toHaveBeenCalledWith("/project", "all");
  await screen.findByText(/Unsaved edits remain/);
  await screen.findByText("readme");
  expect(screen.getByText("+1")).toBeTruthy();
  expect(screen.getByText("−1")).toBeTruthy();
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "F6" });
  expect(screen.queryByText(/Saved changes in/)).toBeNull();
});
it("ignores neighboring files and refuses stale workspaces", async () => {
  mocks.diff.mockResolvedValueOnce({ files: [{ path: "another", patch }] });
  const { rerender } = render(<FileGitChanges owner={owner} path="readme" dirty={false} />);
  fireEvent.click(button());
  await screen.findByText(/Git reported no saved changes/);
  rerender(<FileGitChanges owner={{ ...owner, account: "other" }} path="readme" dirty={false} />);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.queryByRole("button", { name: "Show Git changes" })).toBeNull();
});
it("drops a late diff when the scope changes while Git is reading", async () => {
  let resolve!: (value: unknown) => void;
  const wait = new Promise<unknown>((done) => {
    resolve = done;
  });
  mocks.diff.mockReturnValueOnce(wait);
  render(<FileGitChanges owner={owner} path="readme" dirty={false} />);
  fireEvent.click(button());
  mocks.source = undefined;
  await act(async () => {
    resolve({ files: [{ path: "readme", patch }] });
    await wait;
  });
  expect(screen.queryByText("readme")).toBeNull();
});
