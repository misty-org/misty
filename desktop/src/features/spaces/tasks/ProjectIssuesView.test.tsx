import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { followProjectCheckouts, useProjectRepositoryStore } from "./project_repository_store";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import { ProjectIssuesView } from "./ProjectIssuesView";

const api = vi.hoisted(() => ({
  trackerList: vi.fn(),
  trackerIssue: vi.fn(),
  issues: vi.fn(),
  createIssue: vi.fn(),
  createGitHub: vi.fn(),
  source: vi.fn(),
  commentIssue: vi.fn(),
  setIssueState: vi.fn(),
  onCreateTask: vi.fn(),
  onStartWorkspace: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/agents", () => ({
  useAgentAccountId: () => "person",
  MistyMarkdown: ({ children }: { children: string }) => <span>{children}</span>,
}));
vi.mock("./issue_templates", () => ({
  issueTemplateSource: (...args: unknown[]) => api.source(...args),
}));
vi.mock("@/shared/platform/desktop_os", () => ({ desktopOs: () => "windows" }));

const issue = (number: number) => ({
  number,
  title: "Issue item " + number,
  state: "OPEN",
  author: "someone",
  url: "",
  body: "Body " + number,
  labels: ["bug"],
  assignees: ["user" + number],
  comments: [],
});
function view(checkout = "/tmp/fixture") {
  return (
    <ProjectIssuesView
      checkout={checkout}
      repoLabel="demo"
      webUrl="https://github.com/demo/fixture"
      onCreateTask={api.onCreateTask}
      onStartWorkspace={api.onStartWorkspace}
    />
  );
}
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const draft = () => screen.getByPlaceholderText("Leave a comment") as HTMLTextAreaElement;

beforeEach(() => {
  vi.resetAllMocks();
  api.issues.mockResolvedValue([issue(1), issue(2)]);
  api.commentIssue.mockResolvedValue("");
  api.createIssue.mockResolvedValue("");
  api.createGitHub.mockResolvedValue({ metadataApplied: true });
  api.source.mockReturnValue({
    current: () => true,
    onInvalidate: () => () => undefined,
    read: async () => ({
      revision: "policy",
      viewer: "person",
      templates: [],
      blankIssuesEnabled: true,
    }),
    create: api.createGitHub,
  });
});
afterEach(cleanup);

it("retains separate issue drafts, sending only the selected issue’s comment", async () => {
  render(view());
  await screen.findByPlaceholderText("Leave a comment");
  fireEvent.change(draft(), { target: { value: "First draft" } });
  fireEvent.click(button(/Issue item 2/));
  expect(draft().value).toBe("");
  fireEvent.change(draft(), { target: { value: "Second draft" } });
  fireEvent.keyDown(draft(), { key: "Enter", ctrlKey: true, isComposing: true });
  expect(api.commentIssue).not.toHaveBeenCalled();
  fireEvent.keyDown(draft(), { key: "Enter", ctrlKey: true });
  await waitFor(() =>
    expect(api.commentIssue).toHaveBeenCalledExactlyOnceWith("/tmp/fixture", 2, "Second draft"),
  );
  await waitFor(() => expect(draft().value).toBe(""));
  fireEvent.click(button(/Issue item 1/));
  expect(draft().value).toBe("First draft");
});

it("keeps task and workspace actions separate and targets the active issue", async () => {
  render(view());
  await screen.findByPlaceholderText("Leave a comment");
  fireEvent.click(button(/Issue item 2/));
  expect(api.onStartWorkspace).not.toHaveBeenCalled();
  fireEvent.click(button("Start workspace from issue"));
  expect(api.onStartWorkspace).toHaveBeenCalledExactlyOnceWith(issue(2));
  expect(api.onCreateTask).not.toHaveBeenCalled();
  fireEvent.click(button("Create Misty task from issue"));
  expect(api.onCreateTask).toHaveBeenCalledExactlyOnceWith(issue(2));
});

it("finds exact issue references and assignees, with a clear path back", async () => {
  api.issues.mockResolvedValue([issue(1), issue(11)]);
  render(view());
  await screen.findByPlaceholderText("Leave a comment");
  const search = screen.getByLabelText("Search issues");
  fireEvent.change(search, { target: { value: "#1" } });
  expect(screen.queryByRole("button", { name: /Issue item 11/ })).toBeNull();
  fireEvent.change(search, { target: { value: "user11" } });
  expect(button(/Issue item 11/)).toBeTruthy();
  fireEvent.click(button("Clear filters"));
  expect(button(/Issue item 1$/)).toBeTruthy();
});

it("discards a late refresh and draft when checkout changes", async () => {
  const { rerender } = render(view());
  await screen.findByPlaceholderText("Leave a comment");
  fireEvent.change(draft(), { target: { value: "Private draft" } });
  let finish!: (rows: ReturnType<typeof issue>[]) => void;
  api.issues.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  fireEvent.click(button("Refresh issue"));
  rerender(view("/tmp/other"));
  await screen.findByPlaceholderText("Leave a comment");
  expect(draft().value).toBe("");
  await act(async () => {
    finish([issue(99)]);
  });
  expect(screen.queryByText(/Issue item 99/)).toBeNull();
  expect(button(/Issue item 1/)).toBeTruthy();
});

it("previews a Markdown issue and deduplicates label names before explicit creation", async () => {
  render(view());
  await screen.findByPlaceholderText("Leave a comment");
  fireEvent.click(button("New issue"));
  const dialog = within(await screen.findByRole("dialog"));
  const title = await dialog.findByPlaceholderText("Issue title");
  expect(api.source).toHaveBeenCalledWith(
    "/tmp/fixture",
    "https://github.com/demo/fixture",
    undefined,
  );
  fireEvent.change(title, { target: { value: "New issue title" } });
  fireEvent.change(dialog.getByLabelText("Description"), { target: { value: "Description body" } });
  fireEvent.click(dialog.getByText("Preview"));
  expect(dialog.getByText("Description body")).toBeTruthy();
  fireEvent.change(dialog.getByPlaceholderText("bug, enhancement"), {
    target: { value: "bug,  bug, BUG, feature" },
  });
  fireEvent.keyDown(title, { key: "Enter", repeat: true });
  fireEvent.keyDown(title, { key: "Enter", ctrlKey: true, isComposing: true });
  expect(api.createIssue).not.toHaveBeenCalled();
  expect(api.createGitHub).not.toHaveBeenCalled();
  fireEvent.keyDown(title, { key: "Enter", ctrlKey: true });
  await waitFor(() =>
    expect(api.createGitHub).toHaveBeenCalledExactlyOnceWith({
      title: "New issue title",
      body: "Description body",
      labels: ["bug", "feature"],
      assignees: [],
      revision: "policy",
      templateKey: null,
    }),
  );
});

it("opens the exact closed issue selected across teams", async () => {
  const url = "https://github.com/demo/fixture/issues/2";
  api.issues.mockResolvedValue([issue(1), { ...issue(2), url }]);
  render(
    <ProjectIssuesView
      checkout="/tmp/fixture"
      repoLabel="demo"
      webUrl="https://github.com/demo/fixture"
      initialItem={{ projectId: "p", url, number: 2, filter: "closed" }}
    />,
  );
  await screen.findByText("Body 2");
  expect(api.issues).toHaveBeenCalledWith("/tmp/fixture", "closed");
  expect(screen.queryByText("Body 1")).toBeNull();
});

it("loads an older issue from the verified local checkout and preserves it on refresh", async () => {
  const remote = "https://github.com/demo/fixture";
  const target = {
    projectId: "team",
    url: remote + "/issues/61",
    number: 61,
    filter: "open" as const,
    tracker: { account: "person", remote },
  };
  api.trackerIssue.mockResolvedValue({ ...issue(61), url: target.url });
  render(
    <ProjectIssuesView
      checkout="/tmp/fixture"
      repoLabel="demo"
      webUrl={remote}
      initialItem={target}
    />,
  );
  await screen.findByText("Body 61");
  expect(api.trackerIssue).toHaveBeenCalledExactlyOnceWith(
    "person",
    "/tmp/fixture",
    remote,
    "open",
    target,
  );
  fireEvent.change(draft(), { target: { value: "Keep this draft" } });
  fireEvent.click(button("Refresh issue"));
  await waitFor(() => expect(api.trackerIssue).toHaveBeenCalledTimes(2));
  expect(draft().value).toBe("Keep this draft");
  expect(api.commentIssue).not.toHaveBeenCalled();
});

it("browses paged items from a full individual team list without losing a local draft", async () => {
  const team: SpaceTeam = {
    id: "fixture",
    space_id: "space",
    name: "Demo",
    key: "DEV",
    description: "",
    repository_url: "https://github.com/demo/fixture",
    position: 0,
    owner_user_id: "person",
    role: "admin",
    private: false,
    is_default: false,
    member_count: 1,
    task_count: 0,
    done_count: 0,
    can_manage: true,
    revision: 1,
    created_at: "",
    updated_at: "",
  };
  const checkout = "/tmp/fixture";
  const binding = followProjectCheckouts(
    () => ({ account: "person", profile: "work", spaceId: team.space_id }),
    async () => true,
  );
  try {
    useProjectRepositoryStore.getState().setCheckout(team.id, checkout);
    const local = (n: number) => ({ ...issue(n), url: team.repository_url + "/issues/" + n });
    api.issues.mockResolvedValue(Array.from({ length: 50 }, (_, i) => local(100 - i)));
    const page = (n: number, next?: string) => ({
      repository: "github.com/demo/fixture",
      viewer: "me",
      next,
      items: [
        {
          ...local(n),
          state: "open",
          people: [],
          headBranch: "",
          createdAt: "",
          updatedAt: "",
          isDraft: false,
        },
      ],
    });
    api.trackerList.mockResolvedValueOnce(page(100, "cursor")).mockResolvedValueOnce(page(11));
    api.trackerIssue.mockResolvedValue(local(11));
    render(
      <ProjectIssuesView
        checkout={checkout}
        repoLabel="demo"
        webUrl={team.repository_url!}
        trackerProject={team}
      />,
    );
    await screen.findByText("Body 100");
    fireEvent.change(draft(), { target: { value: "Keep first draft" } });
    expect(api.trackerList).not.toHaveBeenCalled();
    fireEvent.click(button("Browse all issues"));
    const dialog = within(await screen.findByRole("dialog"));
    fireEvent.click(await dialog.findByRole("button", { name: "Load more issues" }));
    fireEvent.click(await dialog.findByRole("button", { name: /Demo #11,/ }));
    await screen.findByText("Body 11");
    expect(api.trackerList).toHaveBeenLastCalledWith(
      "person",
      checkout,
      team.repository_url,
      "issues",
      "open",
      "cursor",
    );
    expect(draft().value).toBe("");
    fireEvent.click(button(/Issue item 100$/));
    expect(draft().value).toBe("Keep first draft");
    expect(api.commentIssue).not.toHaveBeenCalled();
  } finally {
    cleanup();
    binding.stop();
    localStorage.clear();
  }
});
