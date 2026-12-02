import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type * as SharedThreadsModule from "./shared_threads";

const mocks = vi.hoisted(() => ({
  entries: vi.fn(),
  react: vi.fn(),
  continueThread: vi.fn(),
}));

vi.mock("./shared_threads", async (importOriginal) => ({
  ...(await importOriginal<typeof SharedThreadsModule>()),
  sharedThreadsAPI: { entries: mocks.entries, react: mocks.react },
}));
vi.mock("./continuation", () => ({ continueThread: mocks.continueThread }));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({
  MistyMarkdown: ({ children }: { children: string }) => <p>{children}</p>,
}));

import { provideReactionPicker } from "@/shared/lib/reaction_picker";
import { AGENT_THREAD_EVENT } from "./shared_threads";
import { SharedThreadView } from "./SharedThreadView";

const thread = {
  id: "th1",
  space_id: "s1",
  agent_id: "agent-1",
  owner_user_id: "u1",
  owner_name: "Ana",
  title: "Pricing audit",
  state: "resting" as const,
  continued_from: null,
  entries: 4,
  created_at: "2026-11-30T10:00:00Z",
  updated_at: "2026-11-30T10:00:00Z",
};

const entry = (key: string, kind: string, body: string, reactions: unknown[] = []) => ({
  key,
  seq: 1,
  kind,
  body,
  created_at: "2026-11-30T10:00:00Z",
  reactions,
});

const ui = () =>
  render(
    <TooltipProvider>
      <SharedThreadView spaceId="s1" thread={thread} agentName="Scout" agentAvatar={<span />} />
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.entries
    .mockReset()
    .mockResolvedValue([
      entry("1:ask", "ask", "Check the prices", [{ emoji: "👍", count: 2, mine: true }]),
      entry("1:steps", "step", "Read\tpricing.md\nEdited\tprices.json"),
      entry("1:reply", "reply", "Two prices were wrong"),
      entry("1:out", "output", "reports/prices.pdf"),
    ]);
  mocks.react.mockReset().mockResolvedValue(undefined);
  mocks.continueThread.mockClear();
});
afterEach(cleanup);

describe("SharedThreadView", () => {
  it("shows what was asked, the agent's steps folded, its reply and what it made", async () => {
    ui();
    expect(await screen.findByText("Check the prices")).toBeTruthy();
    expect(screen.getByText("Ana")).toBeTruthy();
    expect(screen.getByText("Two prices were wrong")).toBeTruthy();
    expect(screen.getByRole("list", { name: "What it made" })).toBeTruthy();
    const fold = screen.getByRole("button", { name: /2 steps/ });
    fireEvent.click(fold);
    const steps = await screen.findByRole("list", { name: "Steps" });
    expect(within(steps).getByText("pricing.md")).toBeTruthy();
  });

  it("takes back the reader's own reaction and says when a reaction fails", async () => {
    mocks.react.mockRejectedValueOnce(new Error("offline"));
    ui();
    await screen.findByText("Check the prices");
    fireEvent.click(screen.getByRole("button", { name: /👍/ }));
    await waitFor(() =>
      expect(mocks.react).toHaveBeenCalledWith("s1", "th1", "1:ask", "👍", false),
    );
    expect(await screen.findByText("That reaction didn't go through. Try again.")).toBeTruthy();
  });

  it("reacts with an emoji from the picker", async () => {
    provideReactionPicker(({ children, onSelect }) => (
      <span>
        {children}
        <button type="button" onClick={() => onSelect("🎉")}>
          Pick party
        </button>
      </span>
    ));
    ui();
    await screen.findByText("Check the prices");
    fireEvent.click(screen.getAllByRole("button", { name: "Pick party" })[1]!);
    await waitFor(() =>
      expect(mocks.react).toHaveBeenCalledWith("s1", "th1", "1:reply", "🎉", true),
    );
  });

  it("continues the thread as the reader's own", async () => {
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Continue in my thread" }));
    expect(mocks.continueThread).toHaveBeenCalledWith("s1", thread);
  });

  it("reloads when the thread changes on the server", async () => {
    ui();
    await screen.findByText("Check the prices");
    mocks.entries.mockResolvedValue([entry("2:ask", "ask", "And the shipping?")]);
    act(() => {
      window.dispatchEvent(new CustomEvent(AGENT_THREAD_EVENT, { detail: { entity_id: "other" } }));
    });
    expect(mocks.entries).toHaveBeenCalledTimes(1);
    act(() => {
      window.dispatchEvent(
        new CustomEvent(AGENT_THREAD_EVENT, { detail: { payload: { thread_id: "th1" } } }),
      );
    });
    expect(await screen.findByText("And the shipping?")).toBeTruthy();
  });

  it("offers Try again when the thread can't load", async () => {
    mocks.entries.mockRejectedValueOnce(new Error("offline"));
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Check the prices")).toBeTruthy();
  });
});
