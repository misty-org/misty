import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BotJobChange, BotJobRecord, BotJobReport } from "@misty/agent-kit/bots/botJobTypes";
import { useBotsStore } from "@features/agents/sessions";
import { useSpacesStore } from "@features/spaces";
import { BotJobCards } from "./BotJobCards";
import { makeBot, makeJob } from "./bots.testSupport";

const mocks = vi.hoisted(() => ({
  notify: vi.fn(),
  host: vi.fn(),
  spaceRequest: vi.fn(),
  changeBot: vi.fn(),
  createBot: vi.fn(),
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@misty/agent-kit/host/hostRequests", async (original) => ({
  ...(await original<object>()),
  hostTransport: () => ({ request: mocks.host }),
}));
vi.mock("@features/spaces", async (original) => ({
  ...(await original<object>()),
  spaceRequest: mocks.spaceRequest,
}));
vi.mock("./botCards", () => ({ changeBot: mocks.changeBot, createBot: mocks.createBot }));
vi.mock("@api/accountEvents", () => ({ subscribeAccountEvents: () => () => undefined }));

const bot = makeBot();
const change: BotJobChange = {
  project_id: "/work/shop",
  project: "shop",
  branch: "misty/scout/fix-tests",
  base_branch: "main",
  commit: "abc",
  files: [{ path: "src/a.ts", status: "changed", additions: 2, deletions: 1 }],
  files_total: 1,
  additions: 2,
  deletions: 1,
  pushed: false,
  pr_url: "",
};
const report = (more: Partial<BotJobReport> = {}): BotJobReport => ({
  done: "Fixed the failing test.",
  proof: [{ at: "", kind: "test", summary: "npm test", exit_code: 0, passed: true }],
  skipped: [],
  needs_you: [],
  working_seconds: 125,
  cost_cents: 42,
  ...more,
});
const show = (job: BotJobRecord) =>
  render(
    <MemoryRouter>
      <BotJobCards bot={bot} job={job} answered onEditSchedule={vi.fn()} onSwitchAgent={vi.fn()} />
    </MemoryRouter>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  useBotsStore.setState({ account: "me", hydrated: true, botsById: { b1: bot } });
  useSpacesStore.setState({ spaces: [{ id: "s1", name: "Engineering" }] as never });
});
afterEach(cleanup);

describe("a change a Bot made", () => {
  it("shows the size and the tests Misty ran, and pushes only when told", async () => {
    mocks.host.mockResolvedValue({ branch: change.branch, pushed: true, pr_url: "" });
    show(makeJob({ report: report({ change }) }));
    expect(screen.getByText(`1 file, +2 −1 on ${change.branch}`)).toBeTruthy();
    expect(screen.getByText("Tests passed")).toBeTruthy();
    expect(mocks.host).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
    await waitFor(() =>
      expect(mocks.host).toHaveBeenCalledWith("mini", "bot.change.push", { run_id: "queued_m1" }),
    );
    expect(await screen.findByText("Branch pushed")).toBeTruthy();
    // What was pushed can't be thrown away from here any more.
    expect(screen.queryByRole("button", { name: "Discard" })).toBeNull();
  });

  it("opens a draft pull request with the Bot's own words", async () => {
    const pr_url = "https://git.example/pull/1";
    mocks.host.mockResolvedValue({ branch: change.branch, pushed: true, pr_url });
    show(makeJob({ report: report({ change }) }));
    fireEvent.click(screen.getByRole("button", { name: "Open draft pull request" }));
    await waitFor(() =>
      expect(mocks.host).toHaveBeenCalledWith("mini", "bot.change.push", {
        run_id: "queued_m1",
        pull_request: { title: "Fix the tests", body: "Fixed the failing test." },
      }),
    );
    expect(await screen.findByText("Draft pull request open")).toBeTruthy();
  });

  it("pushes only what the owner saw, and shows what is there when that changed", async () => {
    const why = "The Bot's copy changed after you looked at it.";
    const now = {
      ...change,
      tree: "new",
      files_total: 2,
      additions: 9,
      patch: "",
      patch_cut: false,
    };
    mocks.host.mockImplementation((_device: string, action: string, args: { tree?: string }) => {
      if (action === "bot.change.get") return Promise.resolve(now);
      return args.tree === "new"
        ? Promise.resolve({ branch: change.branch, pushed: true, pr_url: "" })
        : Promise.reject(why);
    });
    show(makeJob({ report: report({ change: { ...change, tree: "old" } }) }));
    fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
    expect(await screen.findByText(why)).toBeTruthy();
    expect(await screen.findByText(`2 files, +9 −1 on ${change.branch}`)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
    expect(await screen.findByText("Branch pushed")).toBeTruthy();
    expect(mocks.host).toHaveBeenLastCalledWith("mini", "bot.change.push", {
      run_id: "queued_m1",
      tree: "new",
    });
  });

  it("says why a push failed and lets you try again", async () => {
    mocks.host.mockRejectedValue("The remote refused the push.");
    show(makeJob({ report: report({ change }) }));
    fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
    expect(await screen.findByText("The remote refused the push.")).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Push branch" }).disabled).toBe(
      false,
    );
  });
});

describe("what a job leaves behind", () => {
  it("points out words that don't match what Misty recorded", () => {
    const proof = [
      { at: "", kind: "test" as const, summary: "cargo test", exit_code: 1, passed: false },
    ];
    show(makeJob({ report: report({ done: "All tests passed.", proof }) }));
    expect(screen.getByTestId("bot-report-proof-mismatch")).toBeTruthy();
  });

  it("names what the Bot says is done and nothing recorded shows", () => {
    const not_proven = [{ claim: "Tests pass", why: "No test ran in this job." }];
    show(makeJob({ report: report({ done: "Tests pass.", not_proven }) }));
    expect(screen.getByTestId("bot-report-not-proven").textContent).toContain(
      "No test ran in this job.",
    );
  });

  it("says when an answer couldn't be checked", () => {
    show(makeJob({ report: report({ proof_unchecked: true }) }));
    expect(screen.getByText(/couldn't compare this answer/)).toBeTruthy();
    expect(screen.queryByTestId("bot-report-not-proven")).toBeNull();
  });

  it("posts a suggested reply only when the owner presses Post", async () => {
    mocks.spaceRequest.mockResolvedValue({});
    const reply = { id: "r1", space_id: "s1", channel_id: "c1", text: "Ready for review." };
    show(makeJob({ report: report({ suggested_replies: [reply] }) }));
    expect(mocks.spaceRequest).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByLabelText("Edit suggested Space reply"), {
      target: { value: "Ready." },
    });
    fireEvent.click(screen.getByRole("button", { name: "Post" }));
    await waitFor(() =>
      expect(mocks.spaceRequest).toHaveBeenCalledWith("/spaces/s1/conversations/c1/messages", {
        method: "POST",
        body: JSON.stringify({ content: [{ type: "text", text: "Ready." }] }),
      }),
    );
  });

  it("undoes what a Bot changed about itself with the words from before", async () => {
    useBotsStore.setState({ botsById: { b1: makeBot({ card: { job: "Review pull requests" } }) } });
    mocks.changeBot.mockImplementation(async () =>
      useBotsStore.setState({ botsById: { b1: bot } }),
    );
    const data = {
      bot_id: "b1",
      changed: [{ field: "job", from: "Check CI", to: "Review pull requests" }],
      card_version: 2,
      previous_card_version: 1,
    };
    show(makeJob({ recorded_facts: [{ at: "", kind: "bot_changed", summary: "", data }] }));
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(mocks.changeBot).toHaveBeenCalled());
    expect(mocks.changeBot.mock.calls[0]!.slice(0, 2)).toEqual([
      "b1",
      { card: { job: "Check CI" } },
    ]);
    expect(await screen.findByText("Undone")).toBeTruthy();
  });

  it("shows nothing for a job that only talked", () => {
    const { container } = show(makeJob());
    expect(container.textContent).toBe("");
  });
});
