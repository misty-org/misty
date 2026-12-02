import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ invoke: vi.fn(), keep: vi.fn(), discard: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "acct" }));
vi.mock("@/features/agents/multirun/multirun_api", () => ({
  multirunAPI: { keep: m.keep, discard: m.discard },
  errorText: (reason: Error) => reason.message,
}));

import { NoticeViewport } from "@misty/ui";
import { ThreadLaneRows } from "./ThreadLaneRows";

const lane = {
  multirun: "mr1",
  lane: 2,
  branch: "misty/try-2",
  folder: "/w/2",
  project: "/work/site",
};

const view = (working = false) =>
  render(
    <>
      <ThreadLaneRows conversationId="c1" working={working} />
      <NoticeViewport />
    </>,
  );

beforeEach(() => {
  m.invoke.mockReset().mockResolvedValue(lane);
  m.keep.mockReset().mockResolvedValue(undefined);
  m.discard.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("ThreadLaneRows", () => {
  it("shows nothing for a chat that isn't one of several tries", async () => {
    m.invoke.mockResolvedValue(null);
    const { container } = view();
    await vi.waitFor(() =>
      expect(m.invoke).toHaveBeenCalledWith("thread_lane_of", {
        account: "acct",
        conversation: "c1",
      }),
    );
    expect(container.textContent).toBe("");
  });

  it("keeps a try's changes in the project", async () => {
    view();
    expect(await screen.findByText("misty/try-2")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    expect(await screen.findByText("This thread's changes are in site")).toBeTruthy();
    expect(m.keep).toHaveBeenCalledWith("mr1", 2);
  });

  it("says why keeping failed", async () => {
    m.keep.mockRejectedValue(new Error("Merge conflict in a.ts"));
    view();
    fireEvent.click(await screen.findByRole("button", { name: "Keep changes" }));
    expect(await screen.findByText("Merge conflict in a.ts")).toBeTruthy();
  });

  it("discards a try after asking", async () => {
    view();
    fireEvent.click(await screen.findByRole("button", { name: "Discard" }));
    expect(await screen.findByText("Discard this thread's changes?")).toBeTruthy();
    const buttons = screen.getAllByRole("button", { name: "Discard" });
    fireEvent.click(buttons[buttons.length - 1]!);
    await vi.waitFor(() => expect(m.discard).toHaveBeenCalledWith("mr1"));
    await vi.waitFor(() => expect(screen.queryByText("misty/try-2")).toBeNull());
  });

  it("holds the buttons while the agent works", async () => {
    view(true);
    expect(
      ((await screen.findByRole("button", { name: "Keep changes" })) as HTMLButtonElement).disabled,
    ).toBe(true);
  });
});
