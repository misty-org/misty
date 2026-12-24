import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { createLocalWorkspace, linkedTrackerWorkspace, updateLocalWorkspace } from "./catalog";
import { ExternalTrackerPanel } from "./ExternalTrackerPanel";
import {
  trackerLookup,
  trackedIssues,
  type TrackerStatus,
} from "@misty/work/git/tracker_references";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  open: vi.fn(),
  create: vi.fn(),
  visit: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: host.open }));
const scope = JSON.stringify(["person", "profile", "w", "a"]);
const pane = (owner = scope) => (
  <TooltipProvider>
    <ExternalTrackerPanel
      scope={owner}
      personal={false}
      onClose={vi.fn()}
      onVisit={host.visit}
      onCreate={host.create}
    />
  </TooltipProvider>
);
const linear: TrackerStatus = {
  provider: "linear",
  connected: true,
  connectionId: "v1",
  accountName: "Lee",
  siteUrl: "https://linear.app",
};
const jira: TrackerStatus = { ...linear, provider: "jira", siteUrl: "https://test.atlassian.net" };
const row = {
  id: "item-9",
  provider: linear.provider,
  key: "ABC-123",
  title: "Update layout",
  state: "Backlog",
  url: "https://linear.app/example/issue/ABC-123/slug?utm=extra",
};
const button = (name: string) => screen.getByRole("button", { name });
const click = (name: string) => fireEvent.click(button(name));
const query = async (term: string) => {
  fireEvent.change(await screen.findByRole("searchbox"), { target: { value: term } });
  click("Search");
};
beforeEach(() => {
  vi.resetAllMocks();
  host.invoke.mockImplementation(async (command: string) =>
    command === "repo_issue_tracker_status" ? [linear, jira] : [row],
  );
});
afterEach(cleanup);

it("only searches on request, canonicalizes direct issue links and proposes a workspace without executing", async () => {
  render(pane());
  expect(await screen.findByRole("searchbox")).toBeTruthy();
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("repo_issue_tracker_status", { scope });
  await query(row.url);
  await screen.findByText("ABC-123 · Update layout");
  expect(host.invoke).toHaveBeenLastCalledWith("repo_issue_tracker_search", {
    scope,
    provider: "linear",
    query: row.key,
    connectionId: "v1",
    limit: 50,
  });
  click("Open ABC-123");
  await waitFor(() =>
    expect(host.open).toHaveBeenCalledExactlyOnceWith("https://linear.app/example/issue/ABC-123"),
  );
  click("Start workspace");
  await waitFor(() =>
    expect(host.create).toHaveBeenCalledExactlyOnceWith(
      "ABC-123 Update layout",
      expect.stringMatching(/^[a-f0-9]{64}$/),
    ),
  );
  expect(host.invoke.mock.calls.map(([id]) => id)).toEqual([
    "repo_issue_tracker_status",
    "repo_issue_tracker_search",
    "repo_issue_tracker_status",
    "repo_issue_tracker_status",
  ]);
});

it("rejects unrelated organization, site, unsafe URLs and mismatched issue results", () => {
  const match = trackerLookup(row.url, linear)?.match;
  expect(
    trackedIssues(
      [
        { ...row, url: row.url.replace("example", "another") },
        { ...row, key: "ABC-444" },
        { ...row, url: "file:///tmp/example" },
      ],
      linear,
      match,
    ),
  ).toEqual([]);
  for (const input of [
    "file:///home/person",
    "https://attacker@linear.app/example/issue/ABC-123",
    "http://linear.app/example/issue/ABC-123",
    "https://other.atlassian.net/browse/ABC-123",
  ]) {
    expect(trackerLookup(input, linear)).toBeUndefined();
    expect(trackerLookup(input, jira)).toBeUndefined();
  }
  for (const path of [
    "/browse/ABC-123",
    "/jira/browse/ABC-123",
    "/jira/software/c/projects/ABC/boards/1?selectedIssue=ABC-123",
    "/jira/software/c/projects/ABC/issues/ABC-123",
  ]) {
    expect(trackerLookup(jira.siteUrl + path, jira)).toEqual({
      query: row.key,
      match: { key: row.key, url: jira.siteUrl + "/browse/ABC-123" },
    });
  }
});

it("forgets secret fields immediately and never prints failed credentials or response text", async () => {
  host.invoke
    .mockResolvedValueOnce([{ provider: "linear", connected: false }])
    .mockRejectedValueOnce(new Error("fixture-key"));
  render(pane());
  const input = (await screen.findByLabelText("Linear API key")) as HTMLInputElement;
  fireEvent.change(input, { target: { value: "fixture-key" } });
  click("Connect Linear");
  expect(input.value).toBe("");
  await screen.findByText(/Couldn’t verify/);
  expect(host.invoke).toHaveBeenLastCalledWith("repo_issue_tracker_connect", {
    scope,
    request: { provider: "linear", action: "set_token", accessToken: "fixture-key" },
  });
  expect(document.body.textContent).not.toContain("fixture-key");
});

it("connects Jira only on verified sites and requires review before scoped disconnect", async () => {
  host.invoke
    .mockResolvedValueOnce([linear])
    .mockResolvedValueOnce([{ provider: "jira", connected: false }])
    .mockResolvedValueOnce({});
  render(pane());
  await screen.findByRole("searchbox");
  fireEvent.click(screen.getByText("Jira Cloud"));
  const site = await screen.findByLabelText("Jira Cloud site");
  const token = screen.getByLabelText("Jira API token");
  for (const url of ["https://test.atlassian.net.fake", jira.siteUrl]) {
    fireEvent.change(site, { target: { value: url } });
    fireEvent.change(token, { target: { value: "fixture-token" } });
    click("Connect Jira");
  }
  expect(await screen.findByRole("searchbox")).toBeTruthy();
  expect(host.invoke.mock.calls.filter(([cmd]) => cmd === "repo_issue_tracker_connect")).toEqual([
    [
      "repo_issue_tracker_connect",
      {
        scope,
        request: {
          provider: "jira",
          action: "set_token",
          accessToken: "fixture-token",
          siteUrl: jira.siteUrl,
          email: undefined,
        },
      },
    ],
  ]);
  click("Disconnect");
  click("Keep connection");
  expect(host.invoke).toHaveBeenCalledTimes(4);
  click("Disconnect");
  click("Remove connection");
  expect(host.invoke).toHaveBeenLastCalledWith("repo_issue_tracker_connect", {
    scope,
    request: { provider: "jira", action: "disconnect", connectionId: "v1" },
  });
  await screen.findByRole("searchbox");
});

it("does not open a stale result after another window reconnects", async () => {
  render(pane());
  await query("layout");
  await screen.findByText("ABC-123 · Update layout");
  host.invoke.mockResolvedValueOnce([{ ...linear, connectionId: "v2" }]);
  click("Start workspace");
  await screen.findByText(/tracker connection changed/);
  expect(host.create).not.toHaveBeenCalled();
  expect(screen.queryByText("ABC-123 · Update layout")).toBeNull();
});

it("discards late searches after a Space switch", async () => {
  let done!: (value: unknown) => void;
  host.invoke.mockResolvedValueOnce([linear]).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        done = resolve;
      }),
  );
  const { rerender } = render(pane());
  await query("layout");
  rerender(pane("new-scope"));
  await screen.findByRole("searchbox");
  await act(async () => done([row]));
  expect(screen.queryByText("ABC-123 · Update layout")).toBeNull();
});

it("reopens a current local link, excluding archives and other Spaces", async () => {
  const owner = "linked-scope";
  render(pane(owner));
  await query("layout");
  await screen.findByText("ABC-123 · Update layout");
  click("Start workspace");
  await waitFor(() => expect(host.create).toHaveBeenCalledOnce());
  const ref = host.create.mock.calls[0][1] as string;
  const id = createLocalWorkspace(owner, { name: "Work", status: "todo" }, undefined, ref);
  expect(linkedTrackerWorkspace("another", ref)).toBeUndefined();
  await query("layout");
  await screen.findByText("Open workspace");
  click("Open workspace");
  await waitFor(() => expect(host.visit).toHaveBeenCalledExactlyOnceWith(id));
  updateLocalWorkspace(owner, id, { archived: true });
  expect(linkedTrackerWorkspace(owner, ref)).toBeUndefined();
});

const target = { kind: "edit", key: row.key, id: row.id };
const editor = {
  revision: "snapshot-token",
  ticket: "one-use",
  viewer: "Lee",
  project: "ABC · Team",
  title: "Update layout",
  description: "Existing description",
  types: [],
  priority: 1,
};
const writes = () => host.invoke.mock.calls.filter(([id]) => id === "repo_issue_tracker_apply");
const bindings = { provider: "linear", scope, connectionId: "v1" };
const input = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
function mockEditor(prepare = editor) {
  host.invoke.mockImplementation(async (command: string) => {
    if (command === "repo_issue_tracker_status") return [linear, jira];
    if (command === "repo_issue_tracker_prepare") return prepare;
    if (command === "repo_issue_tracker_apply") return row.key;
    return [row];
  });
}
async function openEdit() {
  render(pane());
  await query("layout");
  fireEvent.click(await screen.findByRole("button", { name: "Edit ABC-123" }));
  await screen.findByDisplayValue(editor.title);
}

it("explicitly reviews a fresh Linear draft before submitting to the same connected team", async () => {
  mockEditor({ ...editor, title: "", description: "", priority: 0 });
  render(pane());
  fireEvent.click(await screen.findByRole("button", { name: "New issue" }));
  input("Team key", "abc");
  click("Find team");
  await screen.findByLabelText("Title");
  expect(host.invoke).toHaveBeenCalledWith("repo_issue_tracker_prepare", {
    ...bindings,
    target: { kind: "create", key: "ABC" },
  });
  input("Title", "  Update layout ");
  input("Description", "A new issue");
  click("Review changes");
  expect(writes()).toEqual([]);
  click("Back");
  expect(screen.getByDisplayValue("A new issue")).toBeTruthy();
  click("Review changes");
  click("Create issue in Linear");
  await waitFor(() => expect(writes()).toHaveLength(1));
  expect(writes()[0][1]).toEqual({
    ...bindings,
    change: {
      target: { kind: "create", key: "ABC" },
      ticket: editor.ticket,
      revision: editor.revision,
      title: "Update layout",
      description: "A new issue",
      priority: 0,
      issueType: null,
    },
  });
  await screen.findByText("ABC-123 · Update layout");
  expect(host.create).not.toHaveBeenCalled();
  expect(host.open).not.toHaveBeenCalled();
});

it("edits only the selected immutable issue ID and searches again on confirmation", async () => {
  mockEditor();
  await openEdit();
  expect(host.invoke).toHaveBeenCalledWith("repo_issue_tracker_prepare", { ...bindings, target });
  expect(button("Review changes").hasAttribute("disabled")).toBeTruthy();
  input("Title", "New title");
  click("Review changes");
  expect(writes()).toHaveLength(0);
  click("Save changes in Linear");
  await waitFor(() => expect(writes()).toHaveLength(1));
  expect(writes()[0][1]).toEqual({
    ...bindings,
    change: {
      target,
      ticket: editor.ticket,
      revision: editor.revision,
      title: "New title",
      description: editor.description,
      priority: 1,
      issueType: null,
    },
  });
  await waitFor(() =>
    expect(host.invoke).toHaveBeenLastCalledWith("repo_issue_tracker_search", {
      ...bindings,
      query: "ABC-123",
      limit: 50,
    }),
  );
});

it("preserves draft contents after an unconfirmed save and never exposes raw network errors", async () => {
  mockEditor();
  await openEdit();
  input("Title", "Keep this");
  click("Review changes");
  host.invoke.mockResolvedValueOnce([linear]).mockRejectedValueOnce(Error("private credential"));
  click("Save changes in Linear");
  await screen.findByText(/Couldn’t verify the change/);
  expect(screen.getByDisplayValue("Keep this")).toBeTruthy();
  expect(document.body.textContent).not.toContain("private credential");
  expect(screen.queryByRole("button", { name: "Save changes in Linear" })).toBeNull();
  expect(writes()).toHaveLength(1);
});

it("rejects a changed connection before invoking an issue mutation", async () => {
  mockEditor();
  await openEdit();
  input("Title", "New");
  click("Review changes");
  host.invoke.mockResolvedValueOnce([{ ...linear, connectionId: "v2" }]);
  click("Save changes in Linear");
  await screen.findByText(/Couldn’t verify the change/);
  expect(writes()).toHaveLength(0);
});

it("stops after a Space switch while verifying account ownership for a write", async () => {
  mockEditor({ ...editor, title: "", description: "", priority: 0 });
  const { rerender } = render(pane());
  fireEvent.click(await screen.findByRole("button", { name: "New issue" }));
  input("Team key", "ABC");
  click("Find team");
  await screen.findByLabelText("Title");
  input("Title", "Unsent");
  click("Review changes");
  let finish!: (value: unknown) => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise((r) => {
        finish = r;
      }),
  );
  click("Create issue in Linear");
  rerender(pane("next"));
  await act(async () => finish([linear]));
  expect(screen.queryByText("Unsent")).toBeNull();
  expect(writes()).toHaveLength(0);
});

it("creates a Jira issue with the confirmed non-subtask type from the current project", async () => {
  const prepared = {
    ...editor,
    title: "",
    description: "",
    priority: null,
    types: [{ id: "7", name: "Bug" }],
  };
  host.invoke.mockImplementation(async (command: string) => {
    if (command === "repo_issue_tracker_status") return [linear, jira];
    if (command === "repo_issue_tracker_prepare") return prepared;
    if (command === "repo_issue_tracker_apply") return "ABC-123";
    return [];
  });
  render(pane());
  await screen.findByRole("searchbox");
  fireEvent.click(screen.getByText("Jira Cloud"));
  fireEvent.click(await screen.findByRole("button", { name: "New issue" }));
  input("Project key", "ABC");
  click("Find project");
  await screen.findByLabelText("Title");
  input("Title", "Regression");
  click("Review changes");
  expect(screen.getByText("Bug")).toBeTruthy();
  expect(writes()).toHaveLength(0);
  click("Create issue in Jira");
  await waitFor(() => expect(writes()).toHaveLength(1));
  expect(writes()[0][1]).toMatchObject({
    provider: "jira",
    scope,
    connectionId: "v1",
    change: {
      target: { kind: "create", key: "ABC" },
      title: "Regression",
      issueType: "7",
      priority: null,
    },
  });
});

const workflow = {
  id: "1",
  name: "Backlog",
  options: [{ id: "12", name: "Start", toId: "4", to: "Active" }],
};
async function selectTransition() {
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};
  fireEvent.keyDown(screen.getByRole("combobox", { name: "Status" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "Start → Active" }));
}
it("confirms the exact Linear state before applying it to the original issue", async () => {
  const snapshot = { ...editor, workflow };
  mockEditor(snapshot);
  await openEdit();
  await selectTransition();
  click("Review changes");
  expect(screen.getByText("Backlog → Active (Start)")).toBeTruthy();
  expect(writes()).toHaveLength(0);
  click("Save changes in Linear");
  await waitFor(() => expect(writes()).toHaveLength(1));
  expect(writes()[0][1]).toMatchObject({
    ...bindings,
    change: { target, transitionId: "12", ticket: editor.ticket, revision: editor.revision },
  });
});

it("rejects ambiguous state IDs before offering a write", async () => {
  const bad = {
    ...editor,
    workflow: { ...workflow, options: [...workflow.options, ...workflow.options] },
  };
  mockEditor(bad);
  render(pane());
  await query("layout");
  fireEvent.click(await screen.findByRole("button", { name: "Edit ABC-123" }));
  await screen.findByText(/Couldn’t read this issue/);
  expect(writes()).toHaveLength(0);
});

it("keeps Jira updates separate and sends only the action id after review", async () => {
  const prepared = { ...editor, priority: null, workflow };
  host.invoke.mockImplementation(async (command: string) => {
    if (command === "repo_issue_tracker_status") return [linear, jira];
    if (command === "repo_issue_tracker_prepare") return prepared;
    if (command === "repo_issue_tracker_apply") return row.key;
    return [{ ...row, id: "44", provider: "jira", url: jira.siteUrl + "/browse/" + row.key }];
  });
  render(pane());
  await screen.findByRole("searchbox");
  fireEvent.click(screen.getByText("Jira Cloud"));
  await query("layout");
  fireEvent.click(await screen.findByRole("button", { name: "Edit ABC-123" }));
  await screen.findByDisplayValue(editor.title);
  input("Title", "Do not write");
  expect(screen.getByRole("combobox", { name: "Status" }).hasAttribute("disabled")).toBe(true);
  input("Title", editor.title);
  await selectTransition();
  expect(screen.getByLabelText("Description").hasAttribute("readonly")).toBe(true);
  click("Review changes");
  expect(writes()).toHaveLength(0);
  click("Save changes in Jira");
  await waitFor(() => expect(writes()).toHaveLength(1));
  expect(writes()[0][1]).toMatchObject({
    provider: "jira",
    change: { target: { ...target, id: "44" }, transitionId: "12", title: editor.title },
  });
});
