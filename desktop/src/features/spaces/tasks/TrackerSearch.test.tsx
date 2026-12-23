import { StrictMode } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TrackerPage } from "@misty/ui";
import { WorkbenchTrackerInbox } from "./WorkbenchTrackerInbox";
import { followProjectCheckouts, useProjectRepositoryStore } from "./project_repository_store";
import type { SpaceProject } from "@misty/work/tasks/task_types";

const trackerList = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/project_repository", () => ({ repositoryForgeAPI: { trackerList } }));
vi.mock("@/features/agents", () => ({ useAgentAccountId: () => "person" }));

let binding: ReturnType<typeof followProjectCheckouts>;
let profile = "work";
beforeEach(() => {
  profile = "work";
  binding = followProjectCheckouts(
    () => ({ account: "person", profile, spaceId: "team" }),
    async () => true,
  );
  useProjectRepositoryStore.getState().setCheckout("one", "/checkout/one");
});
afterEach(() => {
  cleanup();
  binding.stop();
  localStorage.clear();
  vi.resetAllMocks();
});
const page = (
  source: "issues" | "prs",
  host: "github.com" | "gitlab.com",
  start: number,
  count: number,
  next?: string,
): TrackerPage => {
  const gh = host === "github.com";
  const repository = host + "/org/one";
  const route =
    source === "issues" ? (gh ? "issues" : "-/issues") : gh ? "pull" : "-/merge_requests";
  return {
    repository,
    viewer: "me",
    next,
    ...(gh ? { totalCount: 51 } : {}),
    items: Array.from({ length: count }, (_, i) => {
      const number = start + i;
      return {
        number,
        title: number === 51 ? "Résumé search" : "Item " + number,
        author: "alex",
        url: "https://" + repository + "/" + route + "/" + number,
        state: "open",
        isDraft: false,
        labels: number === 51 ? ["bug", "urgent"] : ["bug"],
        people: [],
        createdAt: "",
        updatedAt: "",
        headBranch: "",
        ...(source === "prs" ? { stats: { additions: 3, deletions: 0 } } : {}),
      };
    }),
  };
};
const show = (
  source: "issues" | "prs" = "prs",
  host: "github.com" | "gitlab.com" = "github.com",
) => {
  const project = {
    id: "one",
    name: "One",
    space_id: "team",
    repository_url: "https://" + host + "/org/one",
  } as SpaceProject;
  const select = vi.fn();
  render(
    <StrictMode>
      <WorkbenchTrackerInbox
        spaceId="team"
        projects={[project]}
        source={source}
        refresh={0}
        onProject={vi.fn()}
        onPick={select}
      />
    </StrictMode>,
  );
  return select;
};
const find = (value: string) =>
  fireEvent.change(screen.getByPlaceholderText(/^Search (issues|pull requests)$/), {
    target: { value },
  });

it.each([
  ["issues", "github.com", "gh_after"],
  ["prs", "github.com", "gh_after"],
  ["issues", "gitlab.com", "2"],
  ["prs", "gitlab.com", "2"],
] as const)(
  "finds row 51 in %s on %s without sending the query to the provider",
  async (source, host, cursor) => {
    trackerList
      .mockResolvedValueOnce(page(source, host, 1, 50, cursor))
      .mockResolvedValueOnce(page(source, host, 51, 1));
    const select = show(source, host);
    await screen.findByText("Item 1");
    expect(screen.getByRole("status").textContent).toContain("partial results");
    if (host === "github.com")
      expect(screen.getByRole("status").textContent).toContain("50 of 51 loaded");
    find("resume search");
    const row = await screen.findByText("Résumé search");
    expect(trackerList).toHaveBeenCalledTimes(2);
    expect(trackerList).toHaveBeenLastCalledWith(
      "person",
      "/checkout/one",
      "https://" + host + "/org/one",
      source,
      "open",
      cursor,
    );
    expect(screen.getByRole("status").textContent).toBe(
      (source === "prs" ? "1 pull request" : "1 issue") + ", 51 loaded",
    );
    if (source === "prs") expect(screen.getByText("+3")).toBeTruthy();
    fireEvent.click(row);
    expect(select).toHaveBeenCalledWith(
      expect.objectContaining({
        projectId: "one",
        number: 51,
        tracker: { account: "person", remote: "https://" + host + "/org/one" },
      }),
    );
  },
);

it("isolates continuations by query and discards a late page before it can advance the new cursor", async () => {
  let finish!: (page: TrackerPage) => void;
  const late = new Promise<TrackerPage>((resolve) => {
    finish = resolve;
  });
  trackerList
    .mockResolvedValueOnce(page("prs", "github.com", 1, 50, "base"))
    .mockReturnValueOnce(late)
    .mockResolvedValueOnce(page("prs", "github.com", 51, 1));
  show();
  await screen.findByText("Item 1");
  find("old");
  await waitFor(() => expect(trackerList).toHaveBeenCalledTimes(2));
  find("resume");
  await screen.findByText("Résumé search");
  await act(async () => {
    finish({ ...page("prs", "github.com", 52, 1, "stale"), viewer: "another" });
    await late;
  });
  expect(trackerList.mock.calls.map((args) => args[5])).toEqual([undefined, "base", "base"]);
  expect(screen.getByText("Résumé search")).toBeTruthy();
  expect(screen.queryByText(/sign-in changed/)).toBeNull();
});

it("stops after four additional pages per scan, and follows the remaining cursor only on request", async () => {
  trackerList.mockImplementation(async (...args: unknown[]) => {
    const n = Number(args[5] ?? "1");
    return page(
      "issues",
      "gitlab.com",
      (n - 1) * 50 + 1,
      n === 6 ? 1 : 50,
      n === 6 ? undefined : String(n + 1),
    );
  });
  show("issues", "gitlab.com");
  await screen.findByText("Item 1");
  find("Item 251");
  await waitFor(() => expect(trackerList).toHaveBeenCalledTimes(5));
  expect(screen.getByRole("status").textContent).toContain("250 loaded, partial results");
  fireEvent.click(screen.getByRole("button", { name: "Load more issues" }));
  await screen.findByText("Item 251");
  expect(trackerList).toHaveBeenCalledTimes(6);
  expect(screen.getByRole("status").textContent).not.toContain("partial results");
});

it("cancels a scheduled scan on profile switch", async () => {
  trackerList.mockResolvedValueOnce(page("prs", "github.com", 1, 50, "private"));
  show();
  await screen.findByText("Item 1");
  find("resume");
  act(() => {
    profile = "different";
    binding.sync();
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 360));
  });
  expect(trackerList).toHaveBeenCalledTimes(1);
  expect(screen.queryByText("Item 1")).toBeNull();
});
