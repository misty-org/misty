import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { DiffDisplay } from "@misty/ui";
import { RepositoryDiffFiles } from "./RepositoryDiffFiles";

const api = vi.hoisted(() => ({
  account: "alex",
  generation: 1,
  window: "window",
  profile: "personal",
  space: "team",
  tab: "tab",
  commitDiff: vi.fn(),
  pullRequestDiff: vi.fn(),
  viewedPage: vi.fn(),
  setViewed: vi.fn(),
}));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/account/core", () => ({
  useUserStore: (select: (state: unknown) => unknown) => select({ accountId: api.account }),
}));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewId: () => api.tab,
  useProfileWindowStore: (select: (state: unknown) => unknown) =>
    select({ profile: { id: api.profile }, windowId: api.window }),
  useSpaceWindowStore: (select: (state: unknown) => unknown) =>
    select({ identity: { spaceId: api.space } }),
}));

const display: DiffDisplay = {
  colorScheme: "red-green",
  filesCollapsed: false,
  wrap: false,
  onWrapChange: vi.fn(),
  hideWhitespace: false,
  onHideWhitespaceChange: vi.fn(),
  layout: "auto",
  onLayoutChange: vi.fn(),
};
const pr = {
  number: 9,
  title: "Topic",
  headSha: "aa".repeat(20),
  headRef: "topic",
  author: "alex",
  state: "OPEN",
  isDraft: false,
  baseRef: "main",
  url: "https://github.com/org/repo/pull/9",
};
const patch = {
  files: [
    {
      path: "screen.png",
      added: 0,
      removed: 0,
      patch: "Binary files a/screen.png and b/screen.png differ",
    },
  ],
};
const request = (checkout = "/fixture", headSha = pr.headSha) => (
  <RepositoryDiffFiles
    checkout={checkout}
    spaceId="team"
    pr={{ ...pr, headSha }}
    display={display}
  />
);
const commit = (parentNumber: number) => (
  <RepositoryDiffFiles
    checkout="/fixture"
    spaceId="team"
    sha={"ff".repeat(20)}
    parentNumber={parentNumber}
    display={display}
  />
);
const button = (name: string) => screen.findByRole("button", { name });
beforeEach(() => {
  Object.assign(api, {
    account: "alex",
    generation: 1,
    window: "window",
    profile: "personal",
    space: "team",
    tab: "tab",
  });
  vi.resetAllMocks();
  api.commitDiff.mockResolvedValue(patch);
  api.pullRequestDiff.mockResolvedValue(patch);
  api.viewedPage.mockResolvedValue({
    viewer: "alex",
    baseSha: "ab".repeat(20),
    next: null,
    files: { "screen.png": false },
  });
});
afterEach(cleanup);

it("looks up a fresh patch and progress while restoring manual folds on the same revision", async () => {
  const first = render(request());
  fireEvent.click(await button("Collapse all files"));
  fireEvent.click(await button("Browse changed files"));
  fireEvent.change(screen.getByLabelText("Filter changed files"), {
    target: { value: "temporary" },
  });
  first.unmount();
  const next = render(request());
  await button("Expand all files");
  expect(screen.getByDisplayValue("")).toBeTruthy();
  expect(screen.queryByText("Binary file changed")).toBeNull();
  expect(api.viewedPage).toHaveBeenCalledTimes(2);
  expect(api.pullRequestDiff).toHaveBeenCalledTimes(2);
  expect(api.setViewed).not.toHaveBeenCalled();
  next.unmount();
  const different = render(request("/fixture", "bb".repeat(20)));
  await button("Collapse all files");
  expect(screen.queryByRole("navigation")).toBeNull();
  different.unmount();
  api.pullRequestDiff.mockResolvedValueOnce({
    files: [{ ...patch.files[0], patch: "old mode 100644\nnew mode 100755" }],
  });
  render(request());
  await button("Collapse all files");
  expect(screen.queryByRole("navigation")).toBeNull();
});

it("keeps merge-parent review positions independent on return", async () => {
  const first = render(commit(1));
  fireEvent.click(await button("Collapse all files"));
  first.unmount();
  const second = render(commit(2));
  await button("Collapse all files");
  second.unmount();
  render(commit(1));
  await button("Expand all files");
  expect(api.commitDiff).toHaveBeenCalledTimes(3);
});

it.each(["account", "generation", "profile", "window", "space", "tab", "checkout"])(
  "never transfers a view across a different %s",
  async (field) => {
    const checkout = "/fixture-" + field;
    const first = render(request(checkout));
    fireEvent.click(await button("Collapse all files"));
    first.unmount();
    if (field === "generation") api.generation += 1;
    else if (field !== "checkout") Object.assign(api, { [field]: "other" });
    render(request(field === "checkout" ? "/elsewhere" : checkout));
    await button("Collapse all files");
    expect(screen.getByText("Binary file changed")).toBeTruthy();
  },
);
