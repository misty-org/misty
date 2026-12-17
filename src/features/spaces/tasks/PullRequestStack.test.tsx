import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { deferred } from "@/tests/deferred";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";

const api = vi.hoisted(() => ({
  account: "me",
  generation: 3,
  space: "work",
  profile: "p1",
  invoke: vi.fn(),
  read: vi.fn(),
  merge: vi.fn(),
  auto: vi.fn(),
  rebase: vi.fn(),
  lookup: vi.fn(),
  list: vi.fn(),
  options: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: api.invoke }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: api.profile }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: () => () => {},
}));
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  readAPIAccountId: () => api.account,
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
}));

const webUrl = "https://github.com/org/repo";
const props = {
  checkout: "/approved/repo",
  spaceId: "work",
  repoLabel: "repo",
  webUrl,
  defaultBranch: "main",
};
const pr = (number: number) => ({
  number,
  title: "Change " + number,
  url: webUrl + "/pull/" + number,
  author: "dev",
  headSha: number.toString(16).padStart(40, "a"),
  headRef: "fix-" + number,
  baseRef: "main",
  state: "OPEN",
  isDraft: false,
  autoMerge: false,
  checks: [],
});
const target = {
  account: "me",
  folder: props.checkout,
  remote: webUrl,
  url: pr(52).url,
  number: 52,
  headSha: pr(52).headSha,
};
const stack = {
  number: 6,
  base: "main",
  viewer: "git-user",
  layers: [50, 51, 52, 53].map((number) => ({
    number,
    title: "Change " + number,
    headBranch: pr(number).headRef,
    headSha: pr(number).headSha,
    state: number === 50 ? "merged" : "open",
    isDraft: number === 53,
  })),
};
const settings = {
  viewerDefaultMergeMethod: "SQUASH",
  mergeCommitAllowed: true,
  rebaseMergeAllowed: false,
  squashMergeAllowed: true,
  viewerPermission: "WRITE",
};
const button = (name: string) => screen.findByRole("button", { name });
const click = async (name: string) => fireEvent.click(await button(name));
const single = () => screen.queryByRole("button", { name: "Merge #52" });
const calls = (cmd: string) => api.invoke.mock.calls.filter(([name]) => cmd === name);
const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");

beforeEach(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.resetAllMocks();
  Object.assign(api, { account: "me", generation: 3, space: "work", profile: "p1" });
  api.read.mockResolvedValue(stack);
  api.merge.mockResolvedValue("merged");
  api.list.mockImplementation(async () => [pr(52)]);
  api.options.mockResolvedValue(settings);
  api.invoke.mockImplementation(async (cmd: string, body: unknown) => {
    switch (cmd) {
      case "repo_pr_list":
        return api.list(body);
      case "repo_pr_threads":
        return { threads: [], next: null };
      case "repo_pr_stack_read":
        return api.read(body);
      case "repo_pr_merge_options":
        return api.options(body);
      case "repo_pr_stack_rebase":
        return api.rebase(body);
      case "repo_pr_stack_auto":
        return api.auto(body);
      case "repo_pr_stack_merge":
        return api.merge(body);
      case "repo_tracker_list":
        return api.lookup(body);
      case "repo_pr_merge":
        return "merged";
      default:
        throw Error("Unexpected command " + cmd);
    }
  });
});
afterEach(() => {
  cleanup();
  if (scroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", scroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
});

it("locks single merge while membership is pending or failed, preserves review, then passes a verified target on null", async () => {
  const late = deferred<never>();
  api.read.mockReturnValueOnce(late.promise).mockResolvedValueOnce(null);
  render(<ProjectPullRequestsView {...props} />);
  await screen.findByRole("status", { name: "Checking pull request stack" });
  expect(api.read).toHaveBeenCalledExactlyOnceWith({ target });
  expect(single()).toBeNull();
  expect(await button("Review")).toHaveProperty("disabled", false);
  await act(async () => late.reject(Error("no scope")));
  expect(await button("Refresh stack")).toHaveProperty("disabled", false);
  expect(single()).toBeNull();
  await click("Refresh stack");
  await click("Merge #52");
  const submit = await button("Merge");
  await waitFor(() => expect(submit).toHaveProperty("disabled", false));
  fireEvent.click(submit);
  await waitFor(() =>
    expect(calls("repo_pr_merge")).toEqual([
      [
        "repo_pr_merge",
        {
          folder: props.checkout,
          number: 52,
          method: "squash",
          expectedHeadSha: target.headSha,
          autoMerge: false,
          target,
        },
      ],
    ]),
  );
  expect(api.merge).not.toHaveBeenCalled();
});

it("shows the reviewed viewer, base and pinned revisions only through this layer, then submits the full expected stack once", async () => {
  const late = deferred<string>();
  api.merge.mockReturnValue(late.promise);
  render(<ProjectPullRequestsView {...props} />);
  await click("Merge through #52");
  expect(single()).toBeNull();
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByText(/into main .*@git-user/)).toBeTruthy();
  expect(dialog.getByText("#51 Change 51")).toBeTruthy();
  expect(dialog.getByText("#52 Change 52")).toBeTruthy();
  expect(dialog.queryByText(/Change 50|Change 53/)).toBeNull();
  expect(dialog.queryByText("Rebase")).toBeNull();
  expect(dialog.queryByRole("switch")).toBeNull();
  expect(screen.queryByText("Rebase stack")).toBeNull();
  expect(api.merge).not.toHaveBeenCalled();
  fireEvent.click(await dialog.findByText("Merge commit"));
  const confirm = await button("Confirm stack merge");
  fireEvent.click(confirm);
  fireEvent.click(confirm);
  expect(api.merge).toHaveBeenCalledExactlyOnceWith({ target, expected: stack, method: "merge" });
  expect(calls("repo_pr_merge")).toHaveLength(0);
  await act(async () => late.resolve("merged"));
  await waitFor(() => expect(api.list).toHaveBeenCalledTimes(2));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("opens an off-page lower layer by pinned origin, filter, account, URL and folder", async () => {
  api.lookup.mockResolvedValue(pr(51));
  render(<ProjectPullRequestsView {...props} />);
  await click("Open lower pull request #51");
  await button("Open upper pull request #52");
  expect(api.lookup).toHaveBeenCalledExactlyOnceWith({
    kind: "prs",
    account: "me",
    remote: webUrl,
    folder: props.checkout,
    filter: "open",
    item: { number: 51, url: pr(51).url },
  });
  expect(api.read).toHaveBeenLastCalledWith({
    target: { ...target, number: 51, url: pr(51).url, headSha: pr(51).headSha },
  });
  expect(api.merge).not.toHaveBeenCalled();
});

it("rejects a moved revision or duplicate layer instead of falling back to ordinary merge", async () => {
  api.read
    .mockResolvedValueOnce({
      ...stack,
      layers: stack.layers.map((layer) =>
        layer.number === 52 ? { ...layer, headSha: "e".repeat(40) } : layer,
      ),
    })
    .mockResolvedValueOnce({ ...stack, layers: [...stack.layers, stack.layers[1]] });
  render(<ProjectPullRequestsView {...props} />);
  await click("Refresh stack");
  await waitFor(() => expect(api.read).toHaveBeenCalledTimes(2));
  expect(await button("Refresh stack")).toHaveProperty("disabled", false);
  expect(single()).toBeNull();
  expect(screen.queryByRole("button", { name: "Merge through #52" })).toBeNull();
});

it.each(["account", "space", "profile", "generation"] as const)(
  "invalidates confirmation on %s change",
  async (key) => {
    render(<ProjectPullRequestsView {...props} />);
    await click("Merge through #52");
    const submit = await button("Confirm stack merge");
    await waitFor(() => expect(submit).toHaveProperty("disabled", false));
    if (key === "generation") api.generation++;
    else api[key] = "different";
    fireEvent.click(submit);
    expect(api.merge).not.toHaveBeenCalled();
    act(() => {
      window.dispatchEvent(new Event(apiSessionInvalidEvent));
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(single()).toBeNull();
  },
);

it.each(["pending", "error"])(
  "does not automatically retry after a %s merge outcome",
  async (kind) => {
    if (kind === "pending") api.merge.mockResolvedValue("pending");
    else api.merge.mockRejectedValue(Error("private GitHub response"));
    render(<ProjectPullRequestsView {...props} />);
    await click("Merge through #52");
    const submit = await button("Confirm stack merge");
    await waitFor(() => expect(submit).toHaveProperty("disabled", false));
    fireEvent.click(submit);
    await screen.findByText(/Check GitHub/);
    expect(api.list).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("private GitHub response")).toBeNull();
    expect(single()).toBeNull();
    await click("Refresh stack");
    await button("Merge through #52");
    expect(api.merge).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).toBeNull();
  },
);

it("never submits an unavailable method or a read-only viewer", async () => {
  api.options
    .mockResolvedValueOnce({ ...settings, viewerPermission: "READ" })
    .mockResolvedValueOnce({ ...settings, mergeCommitAllowed: false, squashMergeAllowed: false });
  render(<ProjectPullRequestsView {...props} />);
  await click("Merge through #52");
  await screen.findByText(/write access/);
  expect(await button("Confirm stack merge")).toHaveProperty("disabled", true);
  await click("Cancel");
  await click("Merge through #52");
  await screen.findByText(/no enabled merge method/);
  expect(await button("Confirm stack merge")).toHaveProperty("disabled", true);
  expect(api.merge).not.toHaveBeenCalled();
});

it("leaves GitLab reviews and normal merge alone", async () => {
  const remote = "https://gitlab.com/org/repo";
  api.list.mockResolvedValue([
    { ...pr(52), url: remote + "/-/merge_requests/52", ciHeadSha: pr(52).headSha },
  ]);
  render(<ProjectPullRequestsView {...props} webUrl={remote} />);
  expect(await button("Merge #52")).toHaveProperty("disabled", false);
  expect(await button("Review")).toHaveProperty("disabled", false);
  expect(api.read).not.toHaveBeenCalled();
});

it("requires separate consent for enabling and canceling through the selected layer, never through a generic transition", async () => {
  api.list.mockResolvedValueOnce([pr(52)]).mockResolvedValueOnce([{ ...pr(52), autoMerge: true }]);
  api.auto.mockResolvedValueOnce("enabled").mockResolvedValueOnce("disabled");
  render(<ProjectPullRequestsView {...props} />);
  await click("Auto-merge through #52");
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByText(/It may merge immediately/)).toBeTruthy();
  expect(dialog.getByText("#51 Change 51")).toBeTruthy();
  expect(dialog.queryByText("#53 Change 53")).toBeNull();
  expect(api.auto).not.toHaveBeenCalled();
  await dialog.findByRole("radio", { name: "Squash" });
  await click("Confirm stack auto-merge");
  await button("Cancel stack auto-merge");
  expect(api.auto).toHaveBeenCalledExactlyOnceWith({
    target,
    expected: stack,
    method: "squash",
    enable: true,
  });
  expect(screen.queryByRole("button", { name: "Merge through #52" })).toBeNull();
  expect(single()).toBeNull();
  fireEvent.keyDown(await button("Review"), { key: "Enter" });
  await screen.findByText("Approve");
  expect(screen.queryByText("Disable auto-merge")).toBeNull();
  fireEvent.keyDown(document, { key: "Escape" });
  await waitFor(() => expect(screen.queryByText("Approve")).toBeNull());
  await click("Cancel stack auto-merge");
  await screen.findByText(/cannot undo a completed merge/);
  expect(api.auto).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("radio")).toBeNull();
  const confirm = await button("Confirm cancellation");
  await waitFor(() => expect(confirm).toHaveProperty("disabled", false));
  fireEvent.click(confirm);
  await button("Auto-merge through #52");
  expect(api.auto).toHaveBeenCalledTimes(2);
  expect(api.auto).toHaveBeenLastCalledWith({
    target,
    expected: stack,
    method: null,
    enable: false,
  });
  expect(api.list).toHaveBeenCalledTimes(3);
  expect(api.merge).not.toHaveBeenCalled();
  expect(calls("repo_pr_transition")).toHaveLength(0);
});

it.each(["merged", "error"])(
  "handles an auto-merge %s result without replaying a write or falling back to generic merge",
  async (result) => {
    if (result === "merged") api.auto.mockResolvedValue(result);
    else api.auto.mockRejectedValue("This pull request or stack changed. Refresh the review.");
    render(<ProjectPullRequestsView {...props} />);
    await click("Auto-merge through #52");
    await screen.findByRole("radio", { name: "Squash" });
    await click("Confirm stack auto-merge");
    if (result === "merged") await waitFor(() => expect(api.list).toHaveBeenCalledTimes(2));
    else await screen.findByText("This pull request or stack changed. Refresh the review.");
    expect(api.auto).toHaveBeenCalledTimes(1);
    expect(api.merge).not.toHaveBeenCalled();
    expect(calls("repo_pr_merge")).toHaveLength(0);
  },
);

it("keeps navigation available when a draft below blocks merge and auto-merge", async () => {
  api.read.mockResolvedValue({
    ...stack,
    layers: stack.layers.map((item) => (item.number === 51 ? { ...item, isDraft: true } : item)),
  });
  render(<ProjectPullRequestsView {...props} />);
  expect(await button("Auto-merge through #52")).toHaveProperty("disabled", true);
  expect(await button("Merge through #52")).toHaveProperty("disabled", true);
  expect(await button("Open lower pull request #51")).toHaveProperty("disabled", false);
  expect(api.auto).not.toHaveBeenCalled();
});

const top = { ...pr(53), isDraft: true };
const rebase = async () => {
  api.list.mockResolvedValue([top]);
  render(<ProjectPullRequestsView {...props} />);
  await click("Rebase stack");
  return button("Confirm stack rebase");
};

it.each(["rebased", "unchanged"])(
  "reviews every open head, including a draft, before a single top-layer rebase and refreshes on %s",
  async (outcome) => {
    const late = deferred<string>();
    api.rebase.mockReturnValue(late.promise);
    const confirm = await rebase();
    await waitFor(() => expect(confirm).toHaveProperty("disabled", false));
    const dialog = within(await screen.findByRole("dialog"));
    expect(
      dialog.getByText(/@git-user.*onto main.*temporary checkout.*github.com\/org\/repo/),
    ).toBeTruthy();
    expect(dialog.getByText(/atomic force-with-lease/)).toBeTruthy();
    for (const n of [51, 52, 53])
      expect(dialog.getByText(`fix-${n} at ${pr(n).headSha}`)).toBeTruthy();
    expect(dialog.queryByText(/fix-50/)).toBeNull();
    expect(dialog.queryByRole("radio")).toBeNull();
    expect(api.rebase).not.toHaveBeenCalled();
    fireEvent.click(confirm);
    fireEvent.click(confirm);
    expect(api.rebase).toHaveBeenCalledExactlyOnceWith({
      target: { ...target, number: 53, headSha: top.headSha, url: top.url },
      expected: stack,
    });
    await act(async () => late.resolve(outcome));
    await waitFor(() => expect(api.read).toHaveBeenCalledTimes(2));
    expect(api.merge).not.toHaveBeenCalled();
    expect(api.auto).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  },
);

it("requires write permission and an unchanged account for a stack rebase", async () => {
  api.options.mockResolvedValueOnce({ ...settings, viewerPermission: "READ" });
  const confirm = await rebase();
  await screen.findByText(/GitHub write access/);
  expect(confirm).toHaveProperty("disabled", true);
  await click("Cancel");
  await click("Rebase stack");
  const next = await button("Confirm stack rebase");
  await waitFor(() => expect(next).toHaveProperty("disabled", false));
  api.generation++;
  fireEvent.click(next);
  expect(api.rebase).not.toHaveBeenCalled();
});

it("never replays a refused rebase and requires a fresh review after refresh", async () => {
  api.rebase.mockRejectedValue(Error("provider output"));
  const confirm = await rebase();
  await waitFor(() => expect(confirm).toHaveProperty("disabled", false));
  fireEvent.click(confirm);
  await screen.findByText(/confirm the stack rebase/);
  expect(screen.queryByText("provider output")).toBeNull();
  await click("Refresh stack");
  await button("Rebase stack");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.rebase).toHaveBeenCalledTimes(1);
});

it("prevents a rebase while stack auto-merge is armed", async () => {
  api.list.mockResolvedValue([{ ...top, autoMerge: true }]);
  render(<ProjectPullRequestsView {...props} />);
  expect(await button("Rebase stack")).toHaveProperty("disabled", true);
  expect(api.rebase).not.toHaveBeenCalled();
});

it("shows the refused layer and does not replay a conflict", async () => {
  api.rebase.mockRejectedValue("Couldn’t rebase #51. No remote branches changed.");
  const confirm = await rebase();
  await waitFor(() => expect(confirm).toHaveProperty("disabled", false));
  fireEvent.click(confirm);
  await screen.findByText("Couldn’t rebase #51. No remote branches changed.");
  expect(api.rebase).toHaveBeenCalledTimes(1);
});
