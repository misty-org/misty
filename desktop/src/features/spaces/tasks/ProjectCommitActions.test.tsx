import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { ProjectCommitsView } from "./ProjectCommitsView";

const api = vi.hoisted(() => ({
  account: "owner",
  fallback: "fallback",
  space: "space",
  folder: "/local/project",
  commits: vi.fn(),
  commitDiff: vi.fn(),
  state: vi.fn(),
  apply: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: api,
  repositoryCommitAPI: { state: api.state, apply: api.apply },
}));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("@/features/account/core", () => {
  const getState = () => ({
    me: api.account ? { id: api.account } : undefined,
    accountId: api.fallback,
  });
  return {
    useUserStore: Object.assign((select: (state: unknown) => unknown) => select(getState()), {
      getState,
    }),
  };
});
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewId: () => "tab",
  useProfileWindowStore: (select: (s: unknown) => unknown) =>
    select({ profile: { id: "local" }, windowId: "window" }),
  useSpaceWindowStore: (select: (s: unknown) => unknown) =>
    select({ identity: { spaceId: api.space } }),
}));
const view = () => (
  <ProjectCommitsView
    spaceId={api.space}
    checkout={api.folder}
    repoLabel="project"
    webUrl={null}
    branchLabel="old label"
  />
);
const head = "a".repeat(40),
  target = "b".repeat(40);
const expected = { checkoutId: "test-checkout", head, branch: "main", paused: null };
const tip = {
  sha: head,
  shortSha: head.slice(0, 7),
  author: "A",
  dateIso: "",
  subject: "Tip",
  parentIds: [target],
};
const other = {
  ...tip,
  sha: target,
  shortSha: target.slice(0, 7),
  subject: "Earlier change",
  parentIds: [],
};
const place = { account: "owner", folder: "/local/project" };

beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(api, {
    account: place.account,
    fallback: "fallback",
    folder: place.folder,
    space: "space",
  });
  api.commits.mockResolvedValue([tip, other]);
  api.commitDiff.mockResolvedValue({ files: [] });
  api.state.mockResolvedValue(expected);
  api.apply.mockResolvedValue("applied");
});
afterEach(cleanup);

async function request(label: string, fromDetails = false) {
  const row = await screen.findByRole("button", { name: /Earlier change/ });
  if (fromDetails) {
    fireEvent.click(row);
    fireEvent.keyDown(screen.getByRole("button", { name: "Commit actions" }), { key: "Enter" });
  } else fireEvent.contextMenu(row);
  fireEvent.click(await screen.findByRole("menuitem", { name: label }));
  return screen.findByRole("dialog");
}
const confirm = (dialog: HTMLElement, label: string) =>
  fireEvent.click(within(dialog).getByRole("button", { name: label }));

it.each([
  ["Cherry-pick", "cherryPick", false],
  ["Revert", "revert", true],
] as const)(
  "reviews %s on the intended row and refreshes history and checkout state only after applying it",
  async (label, action, fromDetails) => {
    render(view());
    const dialog = await request(label, fromDetails);
    expect(api.state).toHaveBeenCalledWith(place);
    expect(within(dialog).getByText(target)).toBeTruthy();
    expect(within(dialog).getByText("main")).toBeTruthy();
    expect(within(dialog).getByText(other.subject)).toBeTruthy();
    expect(api.apply).not.toHaveBeenCalled();
    const historyReads = api.commits.mock.calls.length;
    const states = api.state.mock.calls.length;
    confirm(dialog, label);
    await waitFor(() =>
      expect(api.apply).toHaveBeenCalledExactlyOnceWith(place, expected, { action, sha: target }),
    );
    await waitFor(() => expect(api.commits.mock.calls.length).toBeGreaterThan(historyReads));
    expect(api.state.mock.calls.length).toBeGreaterThan(states);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  },
);

it("keeps branch creation local to the reviewed commit and permits cancellation before submission", async () => {
  api.account = "";
  api.apply.mockResolvedValue("branchCreated");
  render(view());
  const first = await request("Create branch here");
  const field = within(first).getByRole("textbox", { name: "Branch name" });
  fireEvent.change(field, { target: { value: "topic..invalid" } });
  confirm(first, "Create branch");
  expect(api.apply).not.toHaveBeenCalled();
  confirm(first, "Cancel");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.apply).not.toHaveBeenCalled();
  const second = await request("Create branch here");
  const name = within(second).getByRole("textbox", { name: "Branch name" }) as HTMLInputElement;
  expect(name.value).toBe("");
  fireEvent.change(name, { target: { value: "fix/sidebar" } });
  confirm(second, "Create branch");
  await waitFor(() =>
    expect(api.apply).toHaveBeenCalledExactlyOnceWith(
      { ...place, account: api.fallback },
      expected,
      { action: "branch", sha: target, name: "fix/sidebar" },
    ),
  );
});

it("follows the conflicting cherry-pick through a separate review of the staged resolution", async () => {
  const paused = {
    operation: "cherryPick",
    sha: target,
    revision: "c".repeat(64),
    canContinue: false,
  };
  const staged = {
    ...expected,
    paused: { ...paused, revision: "d".repeat(64), canContinue: true },
  };
  api.apply.mockImplementationOnce(async () => {
    api.state.mockResolvedValue({ ...expected, paused });
    return "conflict";
  });
  render(view());
  confirm(await request("Cherry-pick"), "Cherry-pick");
  const resume = await screen.findByRole("button", { name: "Continue" });
  expect(resume.hasAttribute("disabled")).toBe(true);
  fireEvent.click(resume);
  expect(api.apply).toHaveBeenCalledTimes(1);
  api.state.mockResolvedValue(staged);
  const reads = api.state.mock.calls.length;
  act(() => checkoutChanged("/unrelated"));
  expect(api.state).toHaveBeenCalledTimes(reads);
  act(() => checkoutChanged(place.folder));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Continue" }).hasAttribute("disabled")).toBe(false),
  );
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText(/staged changes/)).toBeTruthy();
  expect(api.apply).toHaveBeenCalledTimes(1);
  confirm(dialog, "Continue");
  await waitFor(() =>
    expect(api.apply).toHaveBeenLastCalledWith(place, staged, { action: "continue" }),
  );
  expect(api.apply).toHaveBeenCalledTimes(2);
});
it("binds Abort to the reviewed paused revert and warns before resolution edits are lost", async () => {
  const paused = { operation: "revert", sha: target, revision: "e".repeat(64), canContinue: false };
  const state = { ...expected, paused };
  api.state.mockResolvedValue(state);
  api.apply.mockResolvedValue("aborted");
  render(view());
  fireEvent.click(await screen.findByRole("button", { name: "Abort" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText(/discards your in-progress conflict resolutions/)).toBeTruthy();
  expect(api.apply).not.toHaveBeenCalled();
  confirm(dialog, "Abort");
  await waitFor(() =>
    expect(api.apply).toHaveBeenCalledExactlyOnceWith(place, state, { action: "abort" }),
  );
});

it.each(["account", "space", "folder"] as const)(
  "drops an unconfirmed review when the %s changes, even with identical commits",
  async (key) => {
    const panel = render(view());
    const original = await request("Cherry-pick");
    api[key] = key === "folder" ? "/other/project" : "other";
    panel.rerender(view());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(original.isConnected).toBe(false);
    await screen.findByRole("button", { name: /Earlier change/ });
    expect(api.apply).not.toHaveBeenCalled();
  },
);

it.each(["signed out", "unlinked"] as const)(
  "keeps history readable without mutation controls when %s",
  async (condition) => {
    if (condition === "signed out") {
      api.account = "";
      api.fallback = "";
    } else api.state.mockRejectedValue(new Error("This checkout is no longer linked."));
    render(view());
    const row = await screen.findByRole("button", { name: /Earlier change/ });
    fireEvent.contextMenu(row);
    expect(await screen.findByRole("menuitem", { name: "Copy commit hash" })).toBeTruthy();
    expect(
      screen.queryByRole("menuitem", { name: /Cherry-pick|Create branch here|Revert/ }),
    ).toBeNull();
    if (condition === "signed out") expect(api.state).not.toHaveBeenCalled();
    else expect(api.state).toHaveBeenCalledWith(place);
    expect(api.apply).not.toHaveBeenCalled();
  },
);

it("ignores a delayed paused operation read after a checkout refresh", async () => {
  let resolve!: (state: unknown) => void;
  api.state.mockReturnValueOnce(
    new Promise((done) => {
      resolve = done;
    }),
  );
  render(view());
  await screen.findByRole("button", { name: /Earlier change/ });
  act(() => checkoutChanged(place.folder));
  await screen.findByRole("button", { name: /Earlier change/ });
  expect(api.state).toHaveBeenCalledTimes(2);
  await act(async () =>
    resolve({
      ...expected,
      paused: { operation: "revert", sha: target, revision: "c".repeat(64), canContinue: true },
    }),
  );
  expect(screen.queryByRole("button", { name: "Abort" })).toBeNull();
  const dialog = await request("Revert");
  expect(within(dialog).getByText(target)).toBeTruthy();
  expect(api.apply).not.toHaveBeenCalled();
});

it("preserves the reviewed head if the branch moves and requires a fresh review after rejection", async () => {
  const next = { ...expected, head: "e".repeat(40), branch: "feature/sidebar" };
  const reason = "The branch or operation changed. Refresh history and review it again.";
  api.apply.mockRejectedValueOnce(new Error(reason));
  render(view());
  const previous = await request("Revert");
  api.state.mockResolvedValue(next);
  act(() => checkoutChanged(place.folder));
  await waitFor(() => expect(api.state).toHaveBeenCalledTimes(2));
  confirm(previous, "Revert");
  expect(await screen.findByText(reason)).toBeTruthy();
  expect(api.apply).toHaveBeenCalledExactlyOnceWith(place, expected, {
    action: "revert",
    sha: target,
  });
  confirm(previous, "Cancel");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const current = await request("Revert");
  expect(within(current).getByText(next.branch)).toBeTruthy();
  expect(api.apply).toHaveBeenCalledOnce();
  confirm(current, "Revert");
  await waitFor(() =>
    expect(api.apply).toHaveBeenLastCalledWith(place, next, { action: "revert", sha: target }),
  );
});

it("submits once and keeps a late failure out of a new checkout's review", async () => {
  let fail!: (cause: Error) => void;
  api.apply.mockReturnValueOnce(
    new Promise((_resolve, reject) => {
      fail = reject;
    }),
  );
  const panel = render(view());
  const original = await request("Revert");
  confirm(original, "Revert");
  confirm(original, "Revert");
  expect(api.apply).toHaveBeenCalledExactlyOnceWith(place, expected, {
    action: "revert",
    sha: target,
  });
  api.folder = "/other/repo";
  panel.rerender(view());
  const current = await request("Cherry-pick");
  const stateReads = api.state.mock.calls.length;
  await act(async () => fail(new Error("Old checkout error")));
  expect(current.isConnected).toBe(true);
  expect(screen.queryByText("Old checkout error")).toBeNull();
  expect(api.apply).toHaveBeenCalledOnce();
  expect(api.state).toHaveBeenCalledTimes(stateReads);
});
