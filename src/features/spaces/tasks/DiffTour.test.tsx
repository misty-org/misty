import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { useDevicePreferences } from "@/features/settings";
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
  useDevicePreferences.setState({
    ready: true,
    state: { version: 3, values: { "app.git.review_guides": true } },
  });
  Object.assign(api, { profile: "work", generation: 7, space: "team" });
  api.pullRequests.mockResolvedValue([pr]);
  api.pullRequestDiff.mockResolvedValue({ files });
  api.viewedPage.mockResolvedValue(page);
  api.list.mockResolvedValue([target]);
  api.open.mockImplementation(async (_target, _text, guard) => guard());
  Element.prototype.scrollIntoView ??= () => undefined;
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => undefined;
});
afterEach(() => {
  cleanup();
  expect(api.lineComment).not.toHaveBeenCalled();
  expect(api.commentPullRequest).not.toHaveBeenCalled();
  expect(api.setViewed).not.toHaveBeenCalled();
});

const question = "Is the boundary case covered?";
const json = JSON.stringify({
  number: 9,
  headSha,
  stops: [
    {
      title: "First step",
      summary: "Check the contract.",
      excerpts: [{ path, side: "new", start: 17, end: 17 }],
      notes: [{ path, line: 17, title: "Review the value", body: "Inspect this constant." }],
      questions: [question],
    },
  ],
});

async function openTour() {
  render(<ProjectPullRequestsView {...props} />);
  fireEvent.click(await screen.findByRole("radio", { name: "Guide" }));
  await click("Start guided tour");
  await screen.findByRole("dialog", { name: "Guided diff tour" });
  await screen.findByRole("button", { name: "Use agent guide" });
  expect(api.pullRequestDiff).toHaveBeenCalledExactlyOnceWith(props.checkout, 9);
  expect(api.list).not.toHaveBeenCalled();
}
async function prepare() {
  await openTour();
  await click("Use agent guide");
  const field = screen.getByLabelText("Guide JSON");
  fireEvent.change(field, { target: { value: json } });
  fireEvent.keyDown(field, { key: "j" });
  await click("Preview guide");
  expect(await screen.findByText("Preview 2 stops")).toBeTruthy();
  expect(api.list).not.toHaveBeenCalled();
  await click("Use guide");
  const tour = within(await screen.findByRole("dialog", { name: "Agent review guide" }));
  expect(tour.getByText("A. Review the value")).toBeTruthy();
  expect(tour.getByText("-const data = 1;")).toBeTruthy();
  expect(tour.getByText("+const data = 2;")).toBeTruthy();
  expect(api.open).not.toHaveBeenCalled();
  await click("Draft question");
  const draft = (await screen.findByLabelText("Draft")) as HTMLTextAreaElement;
  expect(draft.value).toContain(question);
  expect(draft.value).toContain(headSha);
  expect(draft.value).not.toMatch(/const data|approved|org\/repo|one\.ts/);
  expect(api.open).not.toHaveBeenCalled();
}

it("starts from the Guide tab, navigates only inside the tour, and finishes without changing provider state", async () => {
  await openTour();
  const dialog = screen.getByRole("dialog");
  fireEvent.keyDown(dialog, { key: "j", ctrlKey: true });
  expect(screen.getByText("Stop 1 of 2")).toBeTruthy();
  fireEvent.keyDown(dialog, { key: "j" });
  expect(screen.getByText("Stop 2 of 2")).toBeTruthy();
  fireEvent.keyDown(dialog, { key: "k" });
  expect(screen.getByText("Stop 1 of 2")).toBeTruthy();
  await click("Continue");
  await click("Finish tour");
  expect(screen.queryByRole("dialog")).toBeNull();
  await click("Guided diff tour");
  expect(screen.getByText("Stop 2 of 2")).toBeTruthy();
  expect(api.list).not.toHaveBeenCalled();
});
it("accepts only a reviewed reply and hands off a manually edited private question after rechecking", async () => {
  await prepare();
  fireEvent.change(screen.getByLabelText("Draft"), { target: { value: "My question" } });
  await click("Open draft");
  await waitFor(() =>
    expect(api.open).toHaveBeenCalledExactlyOnceWith(target, "My question", expect.any(Function)),
  );
  expect(api.pullRequestDiff).toHaveBeenCalledTimes(2);
});
it.each(["viewer", "base", "patch", "profile", "space", "generation"])(
  "refuses a stale %s without sending",
  async (reason) => {
    await prepare();
    if (reason === "profile") api.profile = "changed";
    if (reason === "space") api.space = "changed";
    if (reason === "generation") api.generation++;
    if (reason === "base") api.viewedPage.mockResolvedValue({ ...page, baseSha: "ee".repeat(20) });
    if (reason === "viewer") api.viewedPage.mockResolvedValue({ ...page, viewer: "other" });
    if (reason === "patch")
      api.pullRequestDiff.mockResolvedValue({
        files: [{ ...files[0], patch: "different" }, files[1]],
      });
    await click("Open draft");
    await screen.findByRole("alert");
    expect(api.open).not.toHaveBeenCalled();
  },
);

it("forgets a pasted private guide when the session is revoked without a rerender", async () => {
  await openTour();
  await click("Use agent guide");
  fireEvent.change(screen.getByLabelText("Guide JSON"), { target: { value: json } });
  await click("Preview guide");
  await click("Use guide");
  expect(screen.getByText(question)).toBeTruthy();
  fireEvent(window, new Event(apiSessionInvalidEvent));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.queryByText(question)).toBeNull();
  expect(api.list).not.toHaveBeenCalled();
  expect(api.open).not.toHaveBeenCalled();
});
