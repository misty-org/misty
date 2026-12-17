// T3 GitHubIssueTracker.test.ts fixture adapted for the local issue dialog.
// MIT © 2026 T3 Tools Inc. No provider CLI or actual issue creation.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { IssueDialog } from "./IssueDialog";
import { issueTemplateSource, type IssueTemplates } from "./issue_templates";

const fixture = vi.hoisted(() => ({
  account: "person",
  profile: "profile",
  window: "w1",
  space: "team" as string | null,
  generation: 1,
  revoked: vi.fn(),
  invoke: vi.fn(),
  createIssue: vi.fn(),
  onCreated: vi.fn(),
  onClose: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: { createIssue: fixture.createIssue },
}));
vi.mock("@/features/agents", () => ({
  MistyMarkdown: ({ children }: { children: string }) => <span>{children}</span>,
}));
vi.mock("@/native/invoke", () => ({ invoke: fixture.invoke }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => fixture.account,
  readAPISessionGeneration: () => fixture.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: fixture.profile }),
  currentWindowId: () => fixture.window,
  spaceWindow: () => ({ spaceId: fixture.space }),
  onSpaceWindowSwitch: (clear: () => void) => {
    fixture.revoked.mockImplementation(clear);
    return () => fixture.revoked.mockReset();
  },
}));
const repo = "https://github.com/acme/app";
const target = {
  account: "person",
  profile: "profile",
  windowId: "w1",
  spaceId: "team",
  folder: "/linked",
  remote: repo,
};
const page: IssueTemplates = {
  viewer: "person",
  revision: "a".repeat(64),
  blankIssuesEnabled: false,
  templates: [
    {
      key: "bug.yml",
      name: "Bug report",
      title: "[Bug] ",
      about: "Broken behavior",
      body: "### Area\n\n- Web\n- Server (default)",
      labels: ["bug", "help, wanted"],
      assignees: ["octocat"],
    },
    {
      key: "feature.md",
      name: "Feature",
      title: "Feature: ",
      about: "Ideas",
      body: "Describe it",
      labels: [],
      assignees: [],
    },
  ],
};
const view = (open = true, checkout = "/linked", webUrl = repo) => (
  <IssueDialog
    checkout={checkout}
    webUrl={webUrl}
    open={open}
    spaceId="team"
    repoLabel="app"
    labels={new Map()}
    onCreated={fixture.onCreated}
    onClose={fixture.onClose}
  />
);
const create = () => screen.getByRole("button", { name: "Create issue" }) as HTMLButtonElement;
const title = () => screen.getByPlaceholderText("Issue title") as HTMLInputElement;
async function pick(name: string) {
  fireEvent.keyDown(await screen.findByLabelText("Issue template"), { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("option", { name }));
}
const oldScroll = HTMLElement.prototype.scrollIntoView;
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(fixture, {
    account: "person",
    profile: "profile",
    space: "team",
    window: "w1",
    generation: 1,
  });
  HTMLElement.prototype.scrollIntoView = vi.fn();
  fixture.invoke.mockResolvedValue(page);
});
afterEach(() => {
  cleanup();
  HTMLElement.prototype.scrollIntoView = oldScroll;
});

it("requires an explicit choice, preserves edits and submits only the final reviewed template", async () => {
  const submit = deferred<{ metadataApplied: boolean }>();
  fixture.invoke.mockResolvedValueOnce(page).mockReturnValueOnce(submit.promise);
  const { rerender } = render(view(false));
  expect(fixture.invoke).not.toHaveBeenCalled();
  rerender(view());
  await screen.findByText("Posting as @person");
  expect(fixture.invoke).toHaveBeenCalledExactlyOnceWith("repo_github_issue_templates", { target });
  expect(create().disabled).toBe(true);
  expect(screen.queryByPlaceholderText("Issue title")).toBeNull();
  await pick("Bug report");
  expect(title().value).toBe("[Bug] ");
  expect((screen.getByLabelText("Description") as HTMLTextAreaElement).value).toBe(
    page.templates[0]!.body,
  );
  expect((screen.getByPlaceholderText("GitHub usernames") as HTMLInputElement).value).toBe(
    "octocat",
  );
  fireEvent.change(title(), { target: { value: "[Bug] network" } });
  await pick("Feature");
  expect(title().value).toBe("Feature: ");
  await pick("Bug report");
  expect(title().value).toBe("[Bug] network");
  expect(fixture.invoke).toHaveBeenCalledTimes(1);
  fireEvent.change(screen.getByPlaceholderText("GitHub usernames"), {
    target: { value: "alex, Alex" },
  });
  fireEvent.click(create());
  fireEvent.click(create());
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  expect(fixture.invoke).toHaveBeenLastCalledWith("repo_github_create_issue", {
    target,
    draft: {
      templateKey: "bug.yml",
      revision: page.revision,
      title: "[Bug] network",
      body: page.templates[0]!.body,
      labels: ["bug", "help, wanted"],
      assignees: ["alex"],
    },
  });
  expect(fixture.onCreated).not.toHaveBeenCalled();
  await act(async () => submit.resolve({ metadataApplied: false }));
  expect(fixture.onCreated).toHaveBeenCalledOnce();
  expect(fixture.onClose).toHaveBeenCalledOnce();
  expect(fixture.createIssue).not.toHaveBeenCalled();
});

it("keeps blank drafts independent and retries an unavailable template list without posting", async () => {
  fixture.invoke
    .mockRejectedValueOnce("Check GitHub access.")
    .mockResolvedValueOnce({ ...page, blankIssuesEnabled: true });
  render(view());
  fireEvent.click(await screen.findByText("Reload templates"));
  const input = await screen.findByPlaceholderText("Issue title");
  fireEvent.change(input, { target: { value: "Blank draft" } });
  await pick("Bug report");
  fireEvent.click(screen.getByRole("button", { name: "Remove label help, wanted" }));
  await pick("Blank issue");
  expect(title().value).toBe("Blank draft");
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  expect(fixture.createIssue).not.toHaveBeenCalled();
});

it("closes and drops an outstanding submission when the Space changes", async () => {
  const pending = deferred<unknown>();
  fixture.invoke.mockResolvedValueOnce(page).mockReturnValueOnce(pending.promise);
  render(view());
  await pick("Bug report");
  fireEvent.click(create());
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
  act(() => {
    fixture.space = null;
    fixture.revoked();
  });
  await act(async () => pending.resolve({ metadataApplied: true }));
  expect(fixture.onCreated).not.toHaveBeenCalled();
  expect(fixture.onClose).toHaveBeenCalledOnce();
  expect(screen.queryByDisplayValue("[Bug] ")).toBeNull();
});

it("rejects stale loads and blocks blank submissions when no template is available", async () => {
  const pending = deferred<IssueTemplates>();
  fixture.invoke
    .mockReturnValueOnce(pending.promise)
    .mockResolvedValueOnce({ ...page, templates: [] });
  const { rerender } = render(view());
  rerender(view(true, "/other"));
  await screen.findByText(/requires an issue template/);
  await act(async () => pending.resolve(page));
  expect(screen.queryByLabelText("Issue template")).toBeNull();
  expect(create().disabled).toBe(true);
  fireEvent.keyDown(create(), { key: "Enter", ctrlKey: true });
  expect(fixture.invoke).toHaveBeenCalledTimes(2);
});

it("rejects an old policy, another session, a noncanonical link, or the wrong Space before IPC", async () => {
  for (const address of [
    repo + "/issues",
    repo + "/..",
    "https://github.com@elsewhere/acme/app",
    repo + "?query",
  ]) {
    expect(() => issueTemplateSource("/linked", address, "team")).toThrow();
  }
  expect(() => issueTemplateSource("/linked", repo, undefined)).toThrow();
  const source = issueTemplateSource("/linked", repo, "team");
  await source.read();
  const draft = {
    templateKey: null,
    revision: page.revision,
    title: "hello",
    body: "",
    labels: [],
    assignees: [],
  };
  await expect(source.create(draft)).rejects.toThrow();
  await expect(
    source.create({ ...draft, templateKey: "bug.yml", revision: "b".repeat(64) }),
  ).rejects.toThrow();
  for (const next of [
    { profile: "other" },
    { window: "other" },
    { account: "other" },
    { generation: 2 },
    { space: null },
  ]) {
    Object.assign(
      fixture,
      { profile: "profile", account: "person", window: "w1", generation: 1, space: "team" },
      next,
    );
    await expect(source.create({ ...draft, templateKey: "bug.yml" })).rejects.toThrow();
  }
  expect(fixture.invoke).toHaveBeenCalledTimes(1);
});

it("retains the existing non-GitHub creation path", async () => {
  render(view(true, "/local", "https://gitlab.com/team/app"));
  fireEvent.change(title(), { target: { value: "test" } });
  fireEvent.click(create());
  await waitFor(() =>
    expect(fixture.createIssue).toHaveBeenCalledExactlyOnceWith("/local", "test", "", []),
  );
  expect(fixture.invoke).not.toHaveBeenCalled();
});
