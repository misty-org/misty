import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiSessionInvalidEvent } from "@/api/client/session";
import type { Comparison } from "./model_comparison";
import { ModelComparison } from "./ModelComparison";

const host = vi.hoisted(() => ({
  start: vi.fn(),
  providers: vi.fn(),
  review: vi.fn(),
  pick: vi.fn(),
  close: vi.fn(),
  stops: [vi.fn(), vi.fn()],
}));
vi.mock("./channel_hosting", () => ({ useChannelDevicesStore: { subscribe: () => () => {} } }));
vi.mock("@/features/account/core", () => ({ useUserStore: { subscribe: () => () => {} } }));
vi.mock("./comparison_providers", () => ({
  comparisonOptions: host.providers,
  reviewedAgent: vi.fn(),
}));
vi.mock("./model_comparison", () => ({
  selectProviders: host.review,
  comparisonRepository: async () => "https://example.org/project",
  selectComparisonClone: host.pick,
  startComparisons: host.start,
}));
vi.mock("@/features/agents/conversations/composer/MistyMessageAttachments", () => ({
  MistyMessageAttachments: ({ attachments }: { attachments: { name: string }[] }) => (
    <span>{attachments.map((f) => f.name).join(", ")}</span>
  ),
}));
vi.mock("./PrivateFileReview", () => ({ usePrivateOutput: () => ({ answer: "", content: null }) }));
vi.mock("@/features/app-windows", () => ({
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
}));
const review = {
  verify: vi.fn(),
  verifyOwner: vi.fn(),
  prompt: "Review",
  input: {
    planning: true,
    files: [],
    accountId: "me",
    place: { spaceId: "s", agentId: "a", channelId: "c", threadId: "t", projectId: "p" },
  },
  targets: [
    { name: "One", thread: "a" },
    { name: "Two", thread: "b" },
  ],
} as unknown as Comparison;
beforeEach(() => {
  vi.clearAllMocks();
  host.pick.mockResolvedValue({ base: "a".repeat(40), folder: "/clone" });
  host.start.mockImplementation((_review, _checkout, targets: Comparison["targets"], update) =>
    targets.map((target) => {
      update(target, { phase: "preparing" });
      return { target, stop: host.stops[_review.targets.indexOf(target)] };
    }),
  );
});
afterEach(cleanup);

const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
async function start() {
  const panel = render(<ModelComparison review={review} onClose={host.close} />);
  expect(screen.getByRole("button", { name: "Start comparisons" }).hasAttribute("disabled")).toBe(
    true,
  );
  fireEvent.click(await screen.findByRole("button", { name: "Locate local clone" }));
  await screen.findByText(/\/clone/);
  expect(host.start).not.toHaveBeenCalled();
  click("Start comparisons");
  expect(host.start.mock.calls[0][2]).toEqual(review.targets);
  return panel;
}
it("reviews first, keeps runs alive when minimized, and stops only the requested model", async () => {
  const panel = await start();
  click("Minimize");
  expect(host.stops[0]).not.toHaveBeenCalled();
  click("View results");
  click("Stop One");
  expect(host.stops[0]).toHaveBeenCalledOnce();
  expect(host.stops[1]).not.toHaveBeenCalled();
  act(() => host.start.mock.calls[0][3](review.targets[0], { phase: "stopped" }));
  act(() => window.dispatchEvent(new Event(apiSessionInvalidEvent)));
  panel.unmount();
  expect(host.stops[0]).toHaveBeenCalledOnce();
  expect(host.stops[1]).toHaveBeenCalledOnce();
  expect(host.close).toHaveBeenCalledOnce();
});
it("previews attached files and requires an explicit file confirmation even with one CLI", async () => {
  const local = {
    ...review,
    engine: "codex",
    input: { ...review.input, files: [{ id: "attachment_one", name: "review.md" }] },
  } as Comparison;
  render(<ModelComparison review={local} onClose={host.close} />);
  expect(screen.getByText("review.md")).toBeTruthy();
  fireEvent.click(await screen.findByRole("button", { name: "Locate local clone" }));
  const agree = await screen.findByRole("checkbox", { name: /Allow Codex.*1 attached file/ });
  const start = screen.getByRole("button", { name: "Start comparisons" });
  expect(start).toHaveProperty("disabled", true);
  fireEvent.click(agree);
  expect(start).toHaveProperty("disabled", false);
  click("Locate local clone");
  await screen.findByRole("checkbox", { name: /Allow Codex/ });
  expect(start).toHaveProperty("disabled", true);
  expect(host.start).not.toHaveBeenCalled();
});
it("retries just the failed start and preserves finished work", async () => {
  await start();
  const update = host.start.mock.calls[0][3];
  act(() => {
    update(review.targets[0], { phase: "completed", runId: "one" });
    update(review.targets[1], { phase: "failed", error: "Unavailable" });
  });
  click("Retry failed starts");
  expect(host.start.mock.calls[1][2]).toEqual([review.targets[1]]);
  expect(screen.getByText("completed")).toBeTruthy();
  act(() =>
    host.start.mock.calls[1][3](review.targets[1], {
      phase: "failed",
      runId: "two",
      error: "Timed out",
    }),
  );
  expect(screen.queryByText("Retry failed starts")).toBeNull();
  click("Close results");
  expect(host.close).toHaveBeenCalledOnce();
});

it("requires both provider selections, exact profile review and fresh checkout consent", async () => {
  Element.prototype.scrollIntoView ??= () => {};
  const options = ["claude", "codex"].map((engine) => ({
    id: "same",
    engine,
    key: 'model:17:["' + engine + '","c","a"]same',
    name: engine + " same",
    profile: [engine + " profile", "Agent instructions"],
    effort: "low",
  }));
  const chosen = {
    ...review,
    crossProvider: true,
    targets: options.map((provider, i) => ({ ...provider, provider, thread: "thread-" + i })),
  };
  host.providers.mockResolvedValue(options);
  host.review.mockReturnValue(chosen);
  const draft = { ...review, crossProvider: true, targets: [] };
  render(<ModelComparison review={draft} onClose={host.close} />);
  const picker = await screen.findByRole("button", { name: /Comparison models/ });
  fireEvent.click(picker);
  const first = await screen.findByRole("option", { name: /claude same/ });
  fireEvent.click(first);
  fireEvent.click(screen.getByRole("option", { name: /codex same/ }));
  fireEvent.keyDown(screen.getByLabelText("Search models"), { key: "Escape" });
  fireEvent.click(await screen.findByRole("button", { name: "Review providers" }));
  expect(host.review).toHaveBeenCalledWith(draft, options);
  expect(screen.getByText(/codex profile/)).toBeTruthy();
  expect(screen.getByText(/claude profile/)).toBeTruthy();
  expect(host.start).not.toHaveBeenCalled();
  fireEvent.click(await screen.findByRole("button", { name: "Locate local clone" }));
  const agree = await screen.findByRole("checkbox", { name: /Allow both Claude Code and Codex/ });
  expect(screen.getByRole("button", { name: "Start comparisons" })).toHaveProperty(
    "disabled",
    true,
  );
  fireEvent.click(agree);
  expect(screen.getByRole("button", { name: "Start comparisons" })).toHaveProperty(
    "disabled",
    false,
  );
  await act(async () => click("Locate local clone"));
  expect(screen.getByRole("button", { name: "Start comparisons" })).toHaveProperty(
    "disabled",
    true,
  );
  fireEvent.click(agree);
  click("Start comparisons");
  expect(host.start).toHaveBeenCalledOnce();
  expect(host.start.mock.calls[0][5]).toMatchObject({
    review: chosen,
    checkout: { folder: "/clone" },
  });
});

it("keeps unavailable providers closed without creating a checkout", async () => {
  host.providers.mockResolvedValue([{ engine: "codex", key: "A", name: "one" }]);
  render(
    <ModelComparison
      review={{ ...review, crossProvider: true, targets: [] }}
      onClose={host.close}
    />,
  );
  await screen.findByText(/requires Claude Code and Codex/);
  expect(screen.queryByText("Start comparisons")).toBeNull();
  expect(screen.queryByText("Locate local clone")).toBeNull();
  expect(host.start).not.toHaveBeenCalled();
});

it("restores a minimized comparison with live updates and no new launch when returning to this chat", async () => {
  const first = await start();
  click("Minimize");
  first.unmount();
  expect(host.stops[0]).not.toHaveBeenCalled();
  const update = host.start.mock.calls[0][3];
  act(() => {
    update(review.targets[0], { phase: "completed", runId: "first" });
    update(review.targets[1], { phase: "running", runId: "second" });
  });
  render(<ModelComparison review={review} onClose={host.close} />);
  click("View results");
  expect(screen.getByText("completed")).toBeTruthy();
  expect(screen.getByText("running")).toBeTruthy();
  expect(host.start).toHaveBeenCalledOnce();
  click("Stop Two");
  expect(host.stops[1]).toHaveBeenCalledOnce();
  act(() => update(review.targets[1], { phase: "stopped" }));
  click("Close results");
  expect(host.stops[0]).not.toHaveBeenCalled();
  expect(host.close).toHaveBeenCalledOnce();
});

it("cancels offscreen runs on invalidation and ignores late output", async () => {
  const first = await start();
  click("Minimize");
  first.unmount();
  act(() => window.dispatchEvent(new Event(apiSessionInvalidEvent)));
  for (const stop of host.stops) expect(stop).toHaveBeenCalledOnce();
  act(() => host.start.mock.calls[0][3](review.targets[0], { phase: "completed" }));
  render(<ModelComparison review={review} onClose={host.close} />);
  expect(await screen.findByRole("button", { name: "Locate local clone" })).toBeTruthy();
  expect(screen.queryByText("completed")).toBeNull();
  expect(screen.queryByText("View results")).toBeNull();
});

it("still stops the batch when leaving without minimizing", async () => {
  const first = await start();
  first.unmount();
  for (const stop of host.stops) expect(stop).toHaveBeenCalledOnce();
});
