import { it, expect, vi, afterEach, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, act, cleanup } from "@testing-library/react";
import { GithubProjectButton } from "./GithubProjectButton";

const api = vi.hoisted(() => ({
  githubProject: vi.fn(),
  discoverGithubProjects: vi.fn(),
  changeGithubProjectField: vi.fn(),
  open: vi.fn(),
}));
const state = { generation: 7, owns: vi.fn() };
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: api.open }));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("./project_repository_store", () => ({
  shortRepoName: () => "acme/app",
  useProjectRepositoryStore: Object.assign(
    (select: (s: typeof state) => unknown) => select(state),
    { getState: () => state },
  ),
}));
const url = "https://github.com/orgs/acme/projects/2";
const remote = "https://github.com/acme/app";
const page = {
  url,
  viewer: "tester",
  title: "Schedule",
  next: "cursor",
  view: null,
  views: [],
  revision: "config-rev",
  fields: [{ id: "field", kind: "TEXT", name: "Note", options: [] }],
  rows: [
    {
      id: "item",
      url: remote + "/issues/1",
      kind: "Issue",
      number: 1,
      title: "Old item",
      revision: "rev",
      state: "OPEN",
      values: { field: "Hi" },
    },
  ],
};
function click(name: string) {
  fireEvent.click(screen.getByRole("button", { name }));
}
function submit() {
  click("GitHub Projects");
  fireEvent.change(screen.getByLabelText("GitHub project URL"), { target: { value: url } });
  click("Open project");
}
function mount() {
  render(<GithubProjectButton account="user" profile="profile" spaceId="alpha" remote={remote} />);
}
beforeEach(() => {
  state.owns.mockReturnValue(true);
  api.githubProject.mockResolvedValue(page);
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
it("only reads on a user request and pins the catalog while paging", async () => {
  mount();
  expect(api.githubProject).not.toHaveBeenCalled();
  submit();
  await screen.findByText("Schedule");
  click("Next");
  await screen.findByText("Page 2");
  expect(api.githubProject).toHaveBeenLastCalledWith({
    account: "user",
    remote,
    url,
    cursor: "cursor",
    expected: "config-rev",
  });
  click("Previous");
  await screen.findByText("Page 1");
  expect(api.githubProject).toHaveBeenLastCalledWith(
    expect.objectContaining({ cursor: null, expected: "config-rev" }),
  );
});
it("drops a closed dialog's pending page after reopen", async () => {
  let release!: (value: typeof page) => void;
  const early = new Promise<typeof page>((r) => {
    release = r;
  });
  api.githubProject.mockReturnValueOnce(early);
  mount();
  submit();
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  click("GitHub Projects");
  await act(async () => {
    release(page);
    await early;
  });
  expect(screen.queryByText("Schedule")).toBeNull();
});
it("does not transfer a pending write to a replacement account or Space", async () => {
  mount();
  submit();
  await screen.findByText("Schedule");
  click("Edit Note for Issue #1");
  click("Clear value");
  state.owns.mockReturnValue(false);
  click("Confirm change");
  expect(api.changeGithubProjectField).not.toHaveBeenCalled();
});
it("pins the approved revision on changes and retires the review after a lost reply", async () => {
  api.changeGithubProjectField.mockRejectedValueOnce(new Error("sensitive error"));
  mount();
  submit();
  await screen.findByText("Schedule");
  click("Edit Note for Issue #1");
  click("Clear value");
  click("Confirm change");
  await waitFor(() => expect(screen.getByRole("status").textContent).toContain("Couldn’t confirm"));
  expect(api.changeGithubProjectField).toHaveBeenCalledExactlyOnceWith(
    { account: "user", remote, url, cursor: null, expected: "config-rev" },
    { fieldId: "field", itemId: "item", itemRevision: "rev", value: null },
  );
  expect(screen.queryByText(/sensitive error/)).toBeNull();
  expect(screen.queryByText("Confirm change")).toBeNull();
  expect(api.githubProject).toHaveBeenCalledOnce();
});
it("lists only by request, filters personal and organization entries, and opens the selected URL", async () => {
  api.discoverGithubProjects.mockResolvedValue({
    viewer: "tester",
    limited: true,
    projects: [
      { title: "Quarterly", number: 2, owner: "acme", url },
      {
        title: "Personal",
        number: 4,
        owner: "tester",
        url: "https://github.com/users/tester/projects/4",
      },
    ],
  });
  mount();
  click("GitHub Projects");
  expect(api.discoverGithubProjects).not.toHaveBeenCalled();
  click("Browse projects");
  await screen.findByText("Personal");
  expect(api.discoverGithubProjects).toHaveBeenCalledExactlyOnceWith("user", remote);
  expect(screen.getByText(/Some projects are missing/)).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Filter GitHub projects"), { target: { value: "ACME" } });
  expect(screen.queryByText("Personal")).toBeNull();
  fireEvent.click(screen.getByText("Quarterly"));
  await screen.findByText("Schedule");
  expect(api.githubProject).toHaveBeenCalledWith(
    expect.objectContaining({ url, remote, account: "user" }),
  );
});
it("discards a directory that returns after the signed-in desktop changes", async () => {
  let complete!: (result: unknown) => void;
  api.discoverGithubProjects.mockReturnValueOnce(
    new Promise((resolve) => {
      complete = resolve;
    }),
  );
  mount();
  click("GitHub Projects");
  click("Browse projects");
  state.owns.mockReturnValue(false);
  await act(async () =>
    complete({
      viewer: "hidden",
      limited: false,
      projects: [{ title: "Private", number: 2, owner: "acme", url }],
    }),
  );
  expect(screen.queryByText("Private")).toBeNull();
});
