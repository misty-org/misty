import { StrictMode, useState } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TrackerPage } from "@misty/ui";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import { WorkbenchTrackerInbox } from "./WorkbenchTrackerInbox";
import { followProjectCheckouts, useProjectRepositoryStore } from "./project_repository_store";

const api = vi.hoisted(() => ({ trackerList: vi.fn(), retry: vi.fn(), external: vi.fn() }));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: api.external }));
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: api }));
vi.mock("@/features/agents", () => ({ useAgentAccountId: () => "person" }));

const teams = ["alpha", "beta", "missing", "elsewhere", "archived"].map((id) => ({
  id,
  space_id: id === "elsewhere" ? "other" : "team",
  archived_at: id === "archived" ? "yesterday" : null,
  name: id,
  repository_url: "https://github.com/org/" + id,
})) as unknown as SpaceTeam[];

function Lists() {
  const [source, setSource] = useState<"issues" | "prs" | null>(null);
  const [team, setTeam] = useState<string | null>(null);
  return (
    <>
      <button onClick={() => setSource("issues")}>Issues</button>
      <button onClick={() => setSource("prs")}>Pull requests</button>
      {team ? <div>{team + " setup"}</div> : null}
      {source && !team ? (
        <WorkbenchTrackerInbox
          spaceId="team"
          teams={teams}
          source={source}
          refresh={0}
          onTeam={setTeam}
          renderDetail={(shown, item) => <div>{shown.id + " " + item.url}</div>}
        />
      ) : null}
    </>
  );
}
const page = (name: string): TrackerPage => ({
  repository: "github.com/org/" + name,
  viewer: "me",
  items: [
    {
      number: 4,
      title: name + " change",
      url: "https://github.com/org/" + name + "/pull/4",
      state: "open",
      isDraft: false,
      author: name === "beta" ? "me" : "someone",
      labels: [],
      people: [],
      createdAt: "",
      updatedAt: "",
      headBranch: "main",
    },
  ],
});
let profile = "work";
let binding: ReturnType<typeof followProjectCheckouts>;
beforeEach(() => {
  profile = "work";
  binding = followProjectCheckouts(
    () => ({ account: "person", profile, spaceId: "team" }),
    async () => true,
  );
  for (const id of ["alpha", "beta", "elsewhere", "archived"])
    useProjectRepositoryStore.getState().setCheckout(id, "/checkout/" + id);
  api.trackerList.mockImplementation(async (_account: string, folder: string) =>
    page(folder.split("/").pop()!),
  );
});
afterEach(() => {
  cleanup();
  binding.stop();
  localStorage.clear();
  vi.resetAllMocks();
});
const open = () => {
  render(
    <StrictMode>
      <Lists />
    </StrictMode>,
  );
  expect(api.trackerList).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Pull requests"));
};
it("opens the selected repository for duplicate numbers, retains search on return and reads only linked teams", async () => {
  open();
  await screen.findByText("alpha change");
  expect(api.trackerList).toHaveBeenCalledTimes(2);
  expect(api.trackerList).toHaveBeenCalledWith(
    "person",
    "/checkout/beta",
    "https://github.com/org/beta",
    "prs",
    "open",
  );
  const search = screen.getByPlaceholderText("Search pull requests");
  fireEvent.change(search, { target: { value: "beta #4" } });
  expect(screen.queryByText("alpha change")).toBeNull();
  fireEvent.keyDown(search, { key: "Enter" });
  expect(screen.getByText("beta https://github.com/org/beta/pull/4")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "All teams" }));
  expect(screen.getByDisplayValue("beta #4")).toBeTruthy();
  expect(api.trackerList).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "missing" }));
  expect(screen.getByText("missing setup")).toBeTruthy();
});
it("preserves successes on a provider failure and retries without exposing provider stderr", async () => {
  api.trackerList.mockRejectedValueOnce(new Error("private provider stderr"));
  open();
  await screen.findByText("beta change");
  expect(screen.getByText(/Check the linked checkout/)).toBeTruthy();
  expect(screen.queryByText(/private provider/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Retry teams" }));
  await screen.findByText("alpha change");
  expect(api.trackerList).toHaveBeenCalledTimes(3);
  fireEvent.click(screen.getByText("Merged"));
  await waitFor(() =>
    expect(api.trackerList).toHaveBeenLastCalledWith(
      "person",
      "/checkout/beta",
      "https://github.com/org/beta",
      "prs",
      "merged",
    ),
  );
});
it("discards unresolved, previously authorized results after switching profile", async () => {
  let resolve!: (value: TrackerPage) => void;
  const old = new Promise<TrackerPage>((done) => {
    resolve = done;
  });
  api.trackerList.mockReturnValueOnce(old);
  open();
  await screen.findByText("beta change");
  act(() => {
    profile = "personal";
    binding.sync();
  });
  await act(async () => {
    resolve(page("alpha"));
    await old;
  });
  expect(screen.queryByText("alpha change")).toBeNull();
  expect(screen.queryByText("beta change")).toBeNull();
  expect(api.trackerList).toHaveBeenCalledTimes(2);
});

it("saves a named filter only on request, restores it and keeps it local to the profile and list", async () => {
  open();
  await screen.findByText("beta change");
  const find = () => screen.getByPlaceholderText("Search pull requests");
  const menu = () =>
    fireEvent.keyDown(screen.getByRole("button", { name: "Saved pull request views" }), {
      key: "Enter",
    });
  fireEvent.change(find(), { target: { value: "beta #4" } });
  expect(
    Object.keys(localStorage).filter((k) => k.startsWith("misty:workbench:views:")),
  ).toHaveLength(0);
  menu();
  fireEvent.click(await screen.findByRole("menuitem", { name: "Save current view" }));
  const input = await screen.findByRole("textbox", { name: "Name" });
  fireEvent.change(input, { target: { value: "Ready to review" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const key = Object.keys(localStorage).find((k) => k.startsWith("misty:workbench:views:"))!;
  expect(localStorage.getItem(key)).toContain("Ready to review");
  expect(localStorage.getItem(key)).not.toContain("/checkout/");
  fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
  menu();
  fireEvent.click(await screen.findByRole("menuitem", { name: "Ready to review" }));
  expect(screen.getByDisplayValue("beta #4")).toBeTruthy();
  act(() => {
    profile = "another";
    binding.sync();
  });
  menu();
  await screen.findByRole("menuitem", { name: "Save current view" });
  expect(screen.queryByRole("menuitem", { name: "Ready to review" })).toBeNull();
});

it("reads an unlinked provider only after a click and opens the exact result without a folder grant", async () => {
  api.trackerList.mockImplementation(async (_account: string, folder: string | null) =>
    page(folder ? folder.split("/").pop()! : "missing"),
  );
  open();
  await screen.findByText("beta change");
  expect(api.trackerList.mock.calls.some((args) => args[1] === null)).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Read from GitHub" }));
  const result = await screen.findByRole("button", {
    name: /missing #4, missing change, open, open in browser/,
  });
  expect(api.trackerList).toHaveBeenCalledWith(
    "person",
    null,
    "https://github.com/org/missing",
    "prs",
    "open",
  );
  expect(api.trackerList).toHaveBeenCalledTimes(3);
  expect(api.external).not.toHaveBeenCalled();
  api.external.mockResolvedValue(undefined);
  fireEvent.click(result);
  expect(api.external).toHaveBeenCalledExactlyOnceWith("https://github.com/org/missing/pull/4");
  expect(useProjectRepositoryStore.getState().byProjectId.missing).toBeUndefined();
});

const continuation = (name: string): TrackerPage => {
  const data = page(name);
  const row = data.items[0]!;
  return {
    ...data,
    items: [
      { ...row, title: name + " revised" },
      { ...row, number: 2, title: name + " older", url: row.url.replace("/4", "/2") },
    ],
    next: null,
  };
};

it("loads only outstanding cursors, deduplicates moved rows and refreshes from the start with the same search", async () => {
  api.trackerList.mockResolvedValueOnce({ ...page("alpha"), next: "gh_1" });
  open();
  await screen.findByText("alpha change");
  fireEvent.change(screen.getByPlaceholderText("Search pull requests"), {
    target: { value: "alpha" },
  });
  api.trackerList.mockResolvedValueOnce(continuation("alpha"));
  fireEvent.click(screen.getByRole("button", { name: "Load more pull requests" }));
  await screen.findByText("alpha older");
  expect(api.trackerList).toHaveBeenCalledTimes(3);
  expect(api.trackerList).toHaveBeenLastCalledWith(
    "person",
    "/checkout/alpha",
    "https://github.com/org/alpha",
    "prs",
    "open",
    "gh_1",
  );
  expect(screen.getByText("alpha revised")).toBeTruthy();
  expect(screen.queryByText("alpha change")).toBeNull();
  expect(screen.queryByRole("button", { name: "Load more pull requests" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "alpha #2, alpha older, open" }));
  expect(screen.getByText("alpha https://github.com/org/alpha/pull/2")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "All teams" }));
  fireEvent.click(screen.getByRole("button", { name: "Refresh pull requests" }));
  await screen.findByText("alpha change");
  expect(api.trackerList.mock.calls.slice(3).map((args) => args.length)).toEqual([5, 5]);
  expect(screen.queryByText("alpha older")).toBeNull();
  expect(screen.getByDisplayValue("alpha")).toBeTruthy();
  expect(screen.queryByText("beta change")).toBeNull();
});

it("keeps loaded pages on failure and retries the failed cursor without advancing another repository", async () => {
  api.trackerList
    .mockResolvedValueOnce({ ...page("alpha"), next: "gh_A" })
    .mockResolvedValueOnce({ ...page("beta"), next: "gh_B" });
  open();
  await screen.findByText("beta change");
  api.trackerList
    .mockRejectedValueOnce(new Error("secret"))
    .mockResolvedValueOnce({ ...continuation("beta"), next: "gh_C" });
  fireEvent.click(screen.getByRole("button", { name: "Load more pull requests" }));
  await screen.findByText("beta older");
  expect(screen.queryByText(/secret/)).toBeNull();
  expect(screen.getByText("alpha change")).toBeTruthy();
  expect(screen.getAllByRole("button", { name: "Read from GitHub" })).toHaveLength(1);
  api.trackerList.mockResolvedValueOnce(continuation("alpha"));
  fireEvent.click(screen.getByRole("button", { name: "Retry teams" }));
  await screen.findByText("alpha older");
  expect(api.trackerList.mock.calls.map((args) => args[5])).toEqual([
    undefined,
    undefined,
    "gh_A",
    "gh_B",
    "gh_A",
  ]);
  expect(screen.getByText("beta older")).toBeTruthy();
});

it("invalidates unresolved next pages on state changes", async () => {
  let finish!: (page: TrackerPage) => void;
  const late = new Promise<TrackerPage>((resolve) => {
    finish = resolve;
  });
  api.trackerList.mockResolvedValueOnce({ ...page("alpha"), next: "gh_A" });
  open();
  await screen.findByText("beta change");
  api.trackerList.mockReturnValueOnce(late);
  fireEvent.click(screen.getByRole("button", { name: "Load more pull requests" }));
  await waitFor(() => expect(api.trackerList).toHaveBeenCalledTimes(3));
  fireEvent.click(screen.getByText("Closed"));
  await waitFor(() => expect(api.trackerList).toHaveBeenCalledTimes(5));
  await act(async () => {
    finish(continuation("alpha"));
    await late;
  });
  expect(screen.queryByText("alpha older")).toBeNull();
  expect(api.trackerList.mock.calls.at(-1)?.slice(3)).toEqual(["prs", "closed"]);
});

it("rejects a page after the CLI account changes and never mixes it with cached rows", async () => {
  api.trackerList.mockResolvedValueOnce({ ...page("alpha"), next: "gh_A" });
  open();
  await screen.findByText("beta change");
  api.trackerList.mockResolvedValueOnce({ ...continuation("alpha"), viewer: "someone-else" });
  fireEvent.click(screen.getByRole("button", { name: "Load more pull requests" }));
  await screen.findByText(/sign-in changed/);
  expect(screen.queryByText("alpha older")).toBeNull();
  expect(screen.queryByText("alpha change")).toBeNull();
  expect(screen.getByText("beta change")).toBeTruthy();
});

it("loads older items in an explicitly opted-in provider without granting a local team", async () => {
  render(<Lists />);
  fireEvent.click(screen.getByText("Issues"));
  await screen.findByText("beta change");
  api.trackerList.mockResolvedValueOnce({ ...page("missing"), next: "gh_B" });
  fireEvent.click(screen.getByRole("button", { name: "Read from GitHub" }));
  await screen.findByText("missing change");
  api.trackerList.mockResolvedValueOnce(continuation("missing"));
  fireEvent.click(screen.getByRole("button", { name: "Load more issues" }));
  await screen.findByText("missing older");
  expect(api.trackerList).toHaveBeenLastCalledWith(
    "person",
    null,
    "https://github.com/org/missing",
    "issues",
    "open",
    "gh_B",
  );
  expect(useProjectRepositoryStore.getState().byProjectId.missing).toBeUndefined();
});
