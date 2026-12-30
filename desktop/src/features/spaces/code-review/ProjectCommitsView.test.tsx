import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ProjectCommitsView } from "./ProjectCommitsView";

const api = vi.hoisted(() => ({ commits: vi.fn(), commitDiff: vi.fn() }));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));

const commit = (sha: string) => ({
  sha,
  shortSha: sha,
  author: "A",
  dateIso: "",
  subject: `Change ${sha}`,
});
const view = (
  <ProjectCommitsView checkout="/fixture" repoLabel="repo" webUrl={null} branchLabel="main" />
);
beforeEach(() => {
  vi.resetAllMocks();
  api.commits.mockResolvedValue([commit("aaa"), commit("bbb")]);
  api.commitDiff.mockResolvedValue({ files: [] });
});
afterEach(cleanup);

it("loads the selected visible commit, discarding a late response after filtering", async () => {
  let fail!: (cause: Error) => void;
  api.commitDiff.mockReturnValueOnce(
    new Promise((_resolve, reject) => {
      fail = reject;
    }),
  );
  render(view);
  await waitFor(() => expect(api.commitDiff).toHaveBeenCalledExactlyOnceWith("/fixture", "aaa"));
  const filter = screen.getByLabelText("Filter commits");
  fireEvent.change(filter, { target: { value: "bbb" } });
  expect(api.commitDiff).toHaveBeenLastCalledWith("/fixture", "bbb");
  await screen.findByText("No changed files in this commit");
  await act(async () => fail(new Error("old revision")));
  expect(screen.queryByText("old revision")).toBeNull();
  fireEvent.change(filter, { target: { value: "" } });
  expect(api.commitDiff).toHaveBeenLastCalledWith("/fixture", "aaa");
});

it("ignores superseded history and preserves the chosen diff layout across commits", async () => {
  let finish!: (commits: ReturnType<typeof commit>[]) => void;
  api.commits.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  render(view);
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  fireEvent.click(await screen.findByRole("button", { name: "Unified diff" }));
  fireEvent.click(screen.getByRole("button", { name: /Change bbb/ }));
  await act(async () => finish([commit("older")]));
  expect(screen.queryByText("Change older")).toBeNull();
  expect(screen.getByRole("button", { name: "Unified diff" }).getAttribute("aria-pressed")).toBe(
    "true",
  );
  expect(api.commitDiff).toHaveBeenLastCalledWith("/fixture", "bbb");
});

it("pins history pagination to the original tip and retries without losing the selected diff", async () => {
  api.commits
    .mockResolvedValueOnce(Array.from({ length: 100 }, (_, i) => commit("c" + i)))
    .mockRejectedValueOnce(new Error("Network drive unavailable"))
    .mockResolvedValueOnce([commit("c100")]);
  render(view);
  fireEvent.click(await screen.findByRole("button", { name: /Change c91/ }));
  fireEvent.click(screen.getByRole("button", { name: "Load older commits" }));
  const retry = await screen.findByRole("button", { name: "Retry loading commits" });
  expect(screen.getByText("Network drive unavailable")).toBeTruthy();
  fireEvent.click(retry);
  await screen.findByRole("button", { name: /Change c100/ });
  expect(api.commits).toHaveBeenLastCalledWith("/fixture", 100, "c0", 100);
  expect(api.commitDiff).toHaveBeenLastCalledWith("/fixture", "c91");
  expect(screen.queryByRole("button", { name: "Load older commits" })).toBeNull();
});

it("joins pending commit compares across selections and retries failures", async () => {
  let fail!: (error: Error) => void;
  api.commitDiff.mockReturnValueOnce(
    new Promise((_resolve, reject) => {
      fail = reject;
    }),
  );
  render(view);
  const other = await screen.findByRole("button", { name: /Change bbb/ });
  fireEvent.click(other);
  await screen.findByText("No changed files in this commit");
  fireEvent.click(screen.getByRole("button", { name: /Change aaa/ }));
  expect(api.commitDiff).toHaveBeenCalledTimes(2);
  await act(async () => fail(new Error("Offline checkout")));
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await screen.findByText("No changed files in this commit");
  expect(api.commitDiff).toHaveBeenCalledTimes(3);
  fireEvent.click(other);
  expect(api.commitDiff).toHaveBeenCalledTimes(3);
  await screen.findByText("No changed files in this commit");
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(api.commitDiff).toHaveBeenCalledTimes(4));
});
