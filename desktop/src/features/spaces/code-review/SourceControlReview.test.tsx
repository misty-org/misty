import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useDevicePreferences } from "@/features/settings";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { ProjectDiffsView } from "./ProjectDiffsView";
import { SourceDraftAction } from "./SourceDraftAction";
import { workDraftPort } from "@/shared/lib/work_draft_port";

const api = vi.hoisted(() => ({
  account: "alex",
  invoke: vi.fn(),
  pullRequests: vi.fn(),
  mergeOptions: vi.fn(),
  mergePullRequest: vi.fn(),
  createPullRequest: vi.fn(),
  status: vi.fn(),
  workingDiff: vi.fn(),
  commitAndPush: vi.fn(),
  list: vi.fn(),
  open: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: { ...api, submodules: async () => [] },
}));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({
  MistyMarkdown: () => null,
}));
vi.mock("@/native/invoke", () => ({ invoke: api.invoke }));
vi.mock("@/features/account/core", () => ({
  useUserStore: (read: (s: unknown) => unknown) => read({ me: { id: api.account } }),
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewFocused: () => true,
  currentProfile: () => ({ id: "p1" }),
  spaceWindow: () => ({ spaceId: "s1" }),
  useProfileWindowStore: (read: (s: unknown) => unknown) => read({ profile: { id: "p1" } }),
}));

const request = (number: number) => ({
  number,
  headSha: "1234abcd".repeat(5),
  title: "Untrusted title " + number,
  headRef: "ref-" + number,
  author: "A",
  state: "OPEN",
  isDraft: false,
  baseRef: "main",
  url: "",
  checks: [],
  reviewComments: [],
  body: "Shared body",
});
const target = { id: "w1", name: "Launch" };
const props = {
  checkout: "/fixture",
  repoLabel: "fixture",
  defaultBranch: "main",
  webUrl: "https://github.com/org/fixture",
  spaceId: "s1",
};
const view = <ProjectPullRequestsView {...props} />;
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const preferences = (values: Record<string, string | boolean>) =>
  useDevicePreferences.setState({
    ready: true,
    state: {
      version: 3,
      values: Object.fromEntries(
        Object.entries(values).map(([key, value]) => ["app.git." + key, value]),
      ),
    },
  });
beforeEach(() => {
  vi.resetAllMocks();
  workDraftPort.provide({ targets: api.list, open: api.open });
  api.account = "alex";
  api.pullRequests.mockResolvedValue([request(2), request(1)]);
  api.mergeOptions.mockResolvedValue({
    viewerDefaultMergeMethod: "SQUASH",
    squashMergeAllowed: true,
    mergeCommitAllowed: false,
    rebaseMergeAllowed: true,
  });
  api.list.mockReturnValue([target]);
  api.invoke.mockResolvedValue({
    revision: 1,
    state: { guide: "Explain concurrency", writing: "Keep it short" },
  });
});
afterEach(() => {
  cleanup();
  useDevicePreferences.setState({ ready: false, state: null });
});

it("applies initial state and order, then preselects only a permitted method without merging", async () => {
  preferences({ filter: "all", sort: "oldest", merge: "rebase" });
  render(view);
  await screen.findByRole("button", { name: "Merge #2" });
  expect(api.pullRequests).toHaveBeenCalledExactlyOnceWith("/fixture", "all");
  const rows = screen.getAllByRole("button", { name: /Untrusted title/ });
  expect(rows[0].textContent).toContain("title 1");
  fireEvent.click(button("Merge #2"));
  const dialog = within(await screen.findByRole("dialog"));
  await waitFor(() =>
    expect(dialog.getByRole("radio", { name: "Rebase" }).getAttribute("aria-checked")).toBe("true"),
  );
  expect(api.mergePullRequest).not.toHaveBeenCalled();
  fireEvent.click(dialog.getByRole("button", { name: "Merge" }));
  await waitFor(() =>
    expect(api.mergePullRequest).toHaveBeenCalledExactlyOnceWith(
      "/fixture",
      2,
      false,
      "rebase",
      request(2).headSha,
    ),
  );
});

it("keeps GitHub's default when a preferred method is disallowed", async () => {
  preferences({ merge: "merge" });
  render(view);
  fireEvent.click(await screen.findByRole("button", { name: "Merge #2" }));
  const dialog = within(await screen.findByRole("dialog"));
  await waitFor(() =>
    expect(dialog.getByRole("radio", { name: "Squash" }).getAttribute("aria-checked")).toBe("true"),
  );
  expect(api.mergePullRequest).not.toHaveBeenCalled();
});

it("respects the draft default, leaves the form editable and only creates after manual confirmation", async () => {
  preferences({ draft: true, writing_style: "custom" });
  render(view);
  fireEvent.click(await screen.findByRole("button", { name: "New pull request" }));
  const checkbox = screen.getByRole("switch", { name: "Create as draft" });
  expect(checkbox.getAttribute("aria-checked")).toBe("true");
  fireEvent.change(screen.getByPlaceholderText("Pull request title"), {
    target: { value: "Title" },
  });
  fireEvent.click(button("Draft pull request"));
  const draft = (await screen.findByLabelText("Draft")) as HTMLTextAreaElement;
  expect(draft.value).toContain("Keep it short");
  expect(draft.value).toContain("pull request template");
  expect(api.createPullRequest).not.toHaveBeenCalled();
  fireEvent.click(
    within(draft.closest("[role=dialog]") as HTMLElement).getByRole("button", { name: "Cancel" }),
  );
  await waitFor(() => expect(screen.queryByLabelText("Draft")).toBeNull());
  expect((screen.getByPlaceholderText("Pull request title") as HTMLInputElement).value).toBe(
    "Title",
  );
  fireEvent.click(checkbox);
  fireEvent.click(button("Create"));
  await waitFor(() =>
    expect(api.createPullRequest).toHaveBeenCalledExactlyOnceWith(
      "/fixture",
      "Title",
      "",
      "main",
      false,
    ),
  );
});

it("builds a head-specific guide with no remote content and only opens the selected private draft", async () => {
  preferences({ review_guides: true });
  api.invoke.mockResolvedValue({ revision: 1, state: { guide: "Explain concurrency" } });
  render(view);
  fireEvent.click(await screen.findByRole("radio", { name: "Guide" }));
  expect(api.list).not.toHaveBeenCalled();
  fireEvent.click(button("Prepare review guide"));
  const draft = (await screen.findByLabelText("Draft")) as HTMLTextAreaElement;
  expect(draft.value).toContain(request(2).headSha);
  expect(draft.value).toContain("Explain concurrency");
  expect(draft.value).not.toMatch(/Untrusted title|Shared body|\/fixture/);
  expect(api.open).not.toHaveBeenCalled();
  expect(api.list).toHaveBeenCalledOnce();
  fireEvent.change(draft, { target: { value: "My edited guide request" } });
  fireEvent.click(button("Open draft"));
  await waitFor(() =>
    expect(api.open).toHaveBeenCalledExactlyOnceWith("w1", "My edited guide request"),
  );
});

it("uses the staged selection and writing style without committing", async () => {
  preferences({ writing_style: "conventional_commits" });
  api.status.mockResolvedValue({
    branch: "test",
    staged: [{ path: "private.txt", status: "M" }],
    unstaged: [],
    untracked: [],
  });
  api.workingDiff.mockResolvedValue({ files: [] });
  render(<ProjectDiffsView {...props} />);
  await screen.findByText("test");
  fireEvent.click(button("Draft commit message"));
  const draft = (await screen.findByLabelText("Draft")) as HTMLTextAreaElement;
  expect(draft.value).toContain("staged changes only");
  expect(draft.value).toContain("Conventional Commits");
  expect(draft.value).not.toContain("private.txt");
  expect(api.commitAndPush).not.toHaveBeenCalled();
});

it("drops late instructions when the owner changes", async () => {
  preferences({ writing_style: "custom" });
  let done!: (v: unknown) => void;
  api.invoke.mockReturnValue(
    new Promise((resolve) => {
      done = resolve;
    }),
  );
  const action = () => (
    <SourceDraftAction spaceId="s1" context={{ kind: "commit", staged: true }} />
  );
  const { rerender } = render(action());
  fireEvent.click(button("Draft commit message"));
  api.account = "other";
  rerender(action());
  await act(async () => done({ revision: 1, state: { writing: "Alex's private instructions" } }));
  expect(api.list).not.toHaveBeenCalled();
  expect(screen.queryByLabelText("Draft")).toBeNull();
});
