import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  say: vi.fn(),
  stopSaying: vi.fn(),
  speaking: true,
  space: undefined as undefined | { id: string; name: string },
  createThread: vi.fn(),
  rewind: vi.fn(),
  forward: vi.fn(),
  offered: ["fork_at_turn", "rewind"],
}));

vi.mock("@/features/voice", () => ({
  say: m.say,
  stopSaying: m.stopSaying,
  useSpeechSupport: () => ({ speaking: m.speaking }),
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: { getState: () => ({ agents: [{ id: "a1", voice: "nova" }] }) },
}));
vi.mock("@/features/app-windows", () => ({ useSpaceWindowStore: () => "key" }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { maybe: () => ({ sharedWindowSpace: () => m.space }) },
}));
vi.mock("./HandOffDialog", () => ({
  HandOffDialog: (props: { draft: string }) => <div role="dialog">Hand off: {props.draft}</div>,
}));
vi.mock("./side_thread", () => ({ createThreadFrom: m.createThread }));
vi.mock("./thread_rewind", async () => {
  const { create } = await import("zustand");
  return {
    useThreadTurns: create(() => ({ byThread: {} as Record<string, unknown>, moving: {} })),
    rewindThread: m.rewind,
    forwardThread: m.forward,
  };
});
vi.mock("@/features/agents/engines/engine_concepts", () => ({
  useEngineConcepts: () => ({}),
  offers: (_concepts: unknown, concept: string) => m.offered.includes(concept),
}));

import { NoticeViewport } from "@misty/ui";
import { AgentMessageFrame, replyDetails, type AgentMessageToolProps } from "./AgentMessageActions";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useThreadTurns } from "./thread_rewind";

const reply = (extra: Record<string, unknown> = {}) =>
  ({
    id: "m1",
    role: "assistant",
    content: "Done",
    invocationId: "r1",
    state: "completed",
    ...extra,
  }) as never;

function view(props: Partial<AgentMessageToolProps> & { live?: boolean } = {}) {
  const onRetry = vi.fn();
  render(
    <>
      <AgentMessageFrame
        conversationId="c1"
        engine="claude"
        message={reply()}
        text="**Done** with `code`"
        working={false}
        onRetry={onRetry}
        {...props}
        render={(bar, active) => (
          <div data-message-id="m1" data-active={String(active)}>
            message body{bar}
          </div>
        )}
      />
      <NoticeViewport />
    </>,
  );
  return { onRetry };
}

const openMenu = () => fireEvent.contextMenu(screen.getByText("message body"));
const pick = async (name: RegExp | string) =>
  fireEvent.click(await screen.findByRole("menuitem", { name }));

beforeEach(() => {
  m.say.mockReset().mockResolvedValue(undefined);
  m.stopSaying.mockReset().mockResolvedValue(undefined);
  m.speaking = true;
  m.space = undefined;
  m.createThread.mockReset().mockResolvedValue(undefined);
  m.rewind.mockReset().mockResolvedValue(undefined);
  m.forward.mockReset().mockResolvedValue(undefined);
  m.offered = ["fork_at_turn", "rewind"];
  (useMistyStore as unknown as { setState(s: object): void }).setState({
    conversations: [{ id: "c1", agentId: "a1", messages: [reply()] }],
  });
  (useThreadTurns as unknown as { setState(s: object): void }).setState({
    byThread: {},
    moving: {},
  });
  Object.assign(navigator, { clipboard: { writeText: vi.fn().mockResolvedValue(undefined) } });
});
afterEach(cleanup);

describe("AgentMessageFrame", () => {
  it("shows no tools while the reply is still coming", () => {
    view({ message: reply({ state: "streaming" }) });
    expect(screen.getByText("message body")).toBeTruthy();
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });

  it("copies, branches a thread and rates a reply", async () => {
    view();
    fireEvent.click(screen.getByRole("button", { name: "Create thread" }));
    expect(m.createThread).toHaveBeenCalledWith("c1", "m1");
    openMenu();
    await pick("Copy text");
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith("**Done** with `code`");
    openMenu();
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Good response" }));
    const rating = () =>
      (useMistyStore.getState() as { conversations: { messages: { rating?: string }[] }[] })
        .conversations[0]!.messages[0]!.rating;
    expect(rating()).toBe("good");
  });

  it("reads a reply aloud in the agent's voice and stops it", async () => {
    let finish: () => void = () => undefined;
    m.say.mockReturnValue(new Promise<void>((resolve) => (finish = resolve)));
    view();
    openMenu();
    await pick("Read aloud");
    expect(m.say).toHaveBeenCalledWith("Done with code", "nova");
    openMenu();
    await pick("Stop reading");
    expect(m.stopSaying).toHaveBeenCalled();
    await act(async () => finish());
  });

  it("says when reading aloud fails, and offers no reading without speech", async () => {
    m.say.mockRejectedValue("No voice installed");
    view();
    openMenu();
    await pick("Read aloud");
    expect(await screen.findByText("No voice installed")).toBeTruthy();
    cleanup();
    m.speaking = false;
    view();
    openMenu();
    await screen.findByRole("menuitem", { name: "Copy text" });
    expect(screen.queryByRole("menuitem", { name: "Read aloud" })).toBeNull();
  });

  it("rewinds to an earlier turn and forwards to a later one", async () => {
    (useThreadTurns as unknown as { setState(s: object): void }).setState({
      byThread: {
        c1: {
          current: 2,
          turns: [
            { n: 1, runId: "r1" },
            { n: 2, runId: "r2" },
            { n: 3, runId: "r3" },
          ],
        },
      },
      moving: {},
    });
    view();
    openMenu();
    await pick("Rewind to here");
    expect(m.rewind).toHaveBeenCalledWith("c1", 1);
    cleanup();
    m.forward.mockRejectedValue(new Error("Files changed since"));
    view({ message: reply({ invocationId: "r3" }) });
    openMenu();
    await pick("Forward to here");
    expect(await screen.findByText("Files changed since")).toBeTruthy();
  });

  it("offers a person's message to reply to, edit and ask again", async () => {
    const onReply = vi.fn();
    const onEdit = vi.fn();
    const { onRetry } = view({
      message: { id: "m1", role: "user", content: "hi", state: "completed" } as never,
      text: "hi",
      onReply,
      onEdit,
      resendable: true,
    });
    fireEvent.click(screen.getByRole("button", { name: "Edit message" }));
    expect(onEdit).toHaveBeenCalledWith("hi");
    openMenu();
    await pick("Reply");
    expect(onReply).toHaveBeenCalledWith("hi", true);
    openMenu();
    await pick("Ask again");
    expect(onRetry).toHaveBeenCalledWith("hi");
  });

  it("tries a failed turn again and hands a reply off in a shared Space", async () => {
    m.space = { id: "sp", name: "Team" };
    const { onRetry } = view({
      message: reply({ state: "failed", retryable: true }),
      retryPrompt: "do it",
    });
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalledWith("do it");
    openMenu();
    await pick("Hand off");
    expect(screen.getByText("Hand off: **Done** with `code`")).toBeTruthy();
  });

  it("offers an empty message on an engine without threads only what every message has", async () => {
    m.offered = [];
    view({ text: "", message: reply({ invocationId: undefined }) });
    expect(
      screen.getAllByRole("button").map((button) => button.getAttribute("aria-label")),
    ).toEqual(["More"]);
    openMenu();
    const rows = (await screen.findAllByRole("menuitem")).map((row) => row.textContent);
    expect(rows).toEqual(["Add reaction", "Pin message", "Delete message"]);
    cleanup();
    view({ conversationId: undefined, text: "", message: reply({ invocationId: undefined }) });
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });
});

describe("replyDetails", () => {
  it("says when, how long, the tokens and the cost", () => {
    expect(
      replyDetails(
        {
          durationMs: 65000,
          usage: { input: 1200, output: 300, reasoning: 50, cacheRead: 900, costUsd: 0.02 },
        } as never,
        "Today",
      ),
    ).toMatch(/^Today, worked for .+, 1\.2k in, 300 out, 50 reasoning, 900 cached, \$0\.02$/);
    expect(replyDetails({} as never, "Now")).toBe("Now");
  });
});
