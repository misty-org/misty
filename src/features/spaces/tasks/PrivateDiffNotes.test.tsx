import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { canInvokeShortcutCommand, invokeShortcutCommand } from "@/features/shortcuts";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";

const api = vi.hoisted(() => ({
  profile: "work",
  generation: 7,
  space: "team",
  pullRequests: vi.fn(),
  pullRequestDiff: vi.fn(),
  viewedPage: vi.fn(),
  setViewed: vi.fn(),
  lineComment: vi.fn(),
  commentPullRequest: vi.fn(),
  list: vi.fn(),
  open: vi.fn(),
  copy: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({
  MistyMarkdown: () => null,
  listLocalAgentDraftTargets: api.list,
  draftRequestForLocalAgent: api.open,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: api.profile }),
  useProfileWindowStore: (read: (s: unknown) => unknown) =>
    read({ profile: { id: api.profile }, windowId: "one" }),
  useSpaceWindowStore: (read: (s: unknown) => unknown) =>
    read({ identity: { spaceId: api.space } }),
  useWorkspaceViewId: () => "review",
  useWorkspaceViewFocused: () => true,
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: () => () => {},
}));
vi.mock("@/api/client/session", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  readAPIAccountId: () => "alex",
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
}));

const webUrl = "https://github.com/org/repo";
const props = {
  spaceId: "team",
  checkout: "/approved/repo",
  repoLabel: "repo",
  defaultBranch: "main",
  webUrl,
};
const headSha = "01ab".repeat(10);
const baseSha = "02cd".repeat(10);
const pr = {
  number: 9,
  title: "Review #9",
  headSha,
  headRef: "feature",
  baseRef: "main",
  author: "a",
  state: "OPEN",
  isDraft: false,
  url: webUrl + "/pull/9",
};
const target = {
  spaceId: "team",
  threadId: "thread",
  channelId: "channel",
  agentId: "agent",
  threadName: "Private",
  agentName: "A",
};
const path = "src/one.ts";
const other = "src/two.ts";
const files = [path, other].map((name) => ({
  path: name,
  added: 2,
  removed: 1,
  patch: [
    "diff --git a/" + name + " b/" + name,
    "--- a/" + name,
    "+++ b/" + name,
    "@@ -12,2 +17,3 @@",
    "-const data = 1;",
    "+const data = 2;",
    "+const value = 3;",
    " run();",
    "",
  ].join("\n"),
}));
const page = { viewer: "viewer", baseSha, next: null, files: { [path]: false, [other]: false } };
const click = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(api, { profile: "work", generation: 7, space: "team" });
  api.pullRequests.mockResolvedValue([pr]);
  api.pullRequestDiff.mockResolvedValue({ files });
  api.viewedPage.mockResolvedValue(page);
  api.list.mockResolvedValue([target]);
  api.open.mockImplementation(async (_target, _text, guard) => guard());
  api.copy.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: api.copy },
  });
  Element.prototype.scrollIntoView ??= () => undefined;
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => undefined;
});
afterEach(() => {
  cleanup();
  Reflect.deleteProperty(navigator, "clipboard");
  expect(api.lineComment).not.toHaveBeenCalled();
  expect(api.commentPullRequest).not.toHaveBeenCalled();
  expect(api.setViewed).not.toHaveBeenCalled();
});

async function load() {
  render(<ProjectPullRequestsView {...props} />);
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
  await screen.findByText("0/2 viewed");
}
async function add(file = path, body = "My private note", left = false) {
  await click("Add private note in " + file);
  const modal = within(await screen.findByRole("dialog"));
  expect(modal.queryByRole("button", { name: "Post to GitHub" })).toBeNull();
  if (left) fireEvent.click(modal.getByRole("radio", { name: "Original" }));
  else
    fireEvent.change(modal.getByLabelText("Through line (optional)"), { target: { value: "18" } });
  fireEvent.change(modal.getByLabelText("Note"), { target: { value: body } });
  await click("Keep private note");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}
async function start() {
  await load();
  await add();
  await click("Private notes (1)");
  await click("Prepare private draft");
  await screen.findByLabelText("Private agent thread");
  return screen.getByLabelText<HTMLTextAreaElement>("Draft");
}

it("collects separate old and new line ranges, restores them across Overview, and transfers only the reviewed draft", async () => {
  await load();
  await add(path, 'First "quote"\nsecond line');
  await add(other, "Second file", true);
  fireEvent.click(screen.getByRole("radio", { name: "Overview" }));
  fireEvent.click(await screen.findByRole("radio", { name: "Files" }));
  await click("Private notes (2)");
  await click("Copy notes");
  expect(api.copy).toHaveBeenCalledOnce();
  const text = api.copy.mock.calls[0][0];
  for (const value of [
    headSha,
    baseSha,
    path,
    other,
    '"side":"original"',
    '"lines":[12]',
    '"lines":[17,18]',
    JSON.stringify('First "quote"\nsecond line'),
  ])
    expect(text).toContain(value);
  expect(text).not.toContain(props.checkout);
  expect(text).not.toContain("const data");
  expect(api.open).not.toHaveBeenCalled();
  await click("Prepare private draft");
  await screen.findByLabelText("Private agent thread");
  expect(screen.getByLabelText<HTMLTextAreaElement>("Draft").value).toBe(text);
  fireEvent.change(screen.getByLabelText("Draft"), { target: { value: "Reviewed request" } });
  await click("Open draft");
  await waitFor(() =>
    expect(api.open).toHaveBeenCalledExactlyOnceWith(
      target,
      "Reviewed request",
      expect.any(Function),
    ),
  );
  expect(api.viewedPage).toHaveBeenLastCalledWith(props.checkout, {
    number: 9,
    url: pr.url,
    headSha,
    cursor: null,
  });
  expect(await screen.findByRole("button", { name: "Private notes (2)" })).toBeTruthy();
});

it("limits copy and confirmed clear to the chosen file", async () => {
  await load();
  await add();
  await add(other, "Second file", true);
  await click("Private notes (2)");
  fireEvent.keyDown(screen.getByLabelText("Include notes from"), { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("option", { name: other }));
  await click("Copy notes");
  expect(api.copy.mock.calls[0][0]).toContain("Second file");
  expect(api.copy.mock.calls[0][0]).not.toContain(path);
  await click("Clear notes");
  await click("Remove");
  await click("Private notes (1)");
  await click("Copy notes");
  expect(api.copy.mock.calls[1][0]).toContain(path);
  expect(api.copy.mock.calls[1][0]).not.toContain(other);
});

it.each([
  ["viewer", { ...page, viewer: "different" }],
  ["base", { ...page, baseSha: "cd".repeat(20) }],
  ["path", { ...page, files: { [other]: true } }],
])("retains the draft while refusing a changed %s", async (_, changed) => {
  const draft = await start();
  api.viewedPage.mockResolvedValueOnce(changed);
  await click("Open draft");
  await screen.findByText(/Reopen the original review/);
  expect(api.open).not.toHaveBeenCalled();
  expect(draft.value).toContain("My private note");
});

it("rejects a stale head and a profile switch during verification", async () => {
  await start();
  api.viewedPage.mockRejectedValueOnce(Error("head changed: private origin"));
  await click("Open draft");
  await screen.findByText(/Reopen the original review/);
  expect(screen.queryByText(/private origin/)).toBeNull();
  let resolve!: (p: typeof page) => void;
  api.viewedPage.mockReturnValueOnce(
    new Promise((done) => {
      resolve = done;
    }),
  );
  await click("Open draft");
  api.profile = "other";
  await act(async () => resolve(page));
  expect(api.open).not.toHaveBeenCalled();
});

it("only opens the existing private selection menu for a current review with unsent notes", async () => {
  const invoke = () => invokeShortcutCommand("workspace.review_notes", "palette");
  await load();
  expect(invoke()).toBe(false);
  await add();
  await screen.findByRole("button", { name: "Private notes (1)" });
  await waitFor(() => expect(canInvokeShortcutCommand("workspace.review_notes")).toBe(true));
  act(() => {
    expect(invoke()).toBe(true);
  });
  expect(await screen.findByRole("button", { name: "Prepare private draft" })).toBeTruthy();
  expect(api.open).not.toHaveBeenCalled();
  expect(api.list).not.toHaveBeenCalled();
});

it("refuses the registered notes shortcut after a session change", async () => {
  await load();
  await add();
  await screen.findByRole("button", { name: "Private notes (1)" });
  await waitFor(() => expect(canInvokeShortcutCommand("workspace.review_notes")).toBe(true));
  api.generation++;
  expect(invokeShortcutCommand("workspace.review_notes", "palette")).toBe(false);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.open).not.toHaveBeenCalled();
});
