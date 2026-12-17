import { cleanup, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { AgentConversationTranscript } from "@/features/agents/conversations/view/AgentConversationTranscript";
import { buildComposerPromptHistoryEntries } from "@/features/agents/conversations/composer/thread_prompt_history";
import { conversationTurns } from "@/features/agents/conversations/view/conversation_turns";
import { threadTranscript } from "./ThreadComments";
import { threadIdentity } from "./ThreadMessage";
import { threadPositions } from "./thread_moves";
import { addPending, fetchMessageAt, rememberRow, useThreadStore } from "./thread_store";
import { threadAPI } from "./thread_api";
import type { AgentThreadMessageRow } from "./thread_types";

const calls = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  retry: vi.fn(),
  seed: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: calls.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "member" }));
vi.mock("@/features/agents/turns/turn_items_store", () => ({ seedTurnItems: calls.seed }));
vi.mock("@/features/agents/plans/AgentPlanCard", () => ({ AgentPlanCard: () => null }));
vi.mock("@/features/agents/conversations/view/AgentChatFaces", () => ({
  messageStamp: () => ({ time: "10:00", full: "10:00" }),
}));
vi.mock("@/features/agents/conversations/view/AgentTranscriptParts", () => ({
  SummarizedDivider: () => null,
}));
vi.mock("@/features/agents/conversations/view/AgentWelcome", () => ({ AgentWelcome: () => null }));
vi.mock("@/features/agents/conversations/view/MessageDeleteHost", () => ({
  MessageDeleteHost: ({ children }: { children: React.ReactNode }) => children,
}));
vi.mock("@/features/agents/conversations/view/AgentMessage", () => ({
  AgentMessage: ({
    message,
    retryPrompt,
  }: {
    message: { id: string; content: string };
    retryPrompt?: string;
  }) => (
    <div data-message-id={message.id} data-retry={retryPrompt}>
      {message.content}
    </div>
  ),
}));

const place = {
  spaceId: "space",
  channelId: "channel",
  threadId: "thread",
  agentId: "agent",
  projectId: "project",
};
const people = { me: "member", nameOf: vi.fn(() => "Morgan"), versionOf: () => undefined };
const entry = () => useThreadStore.getState().threads[place.threadId]!;
let unique = 0;
function row(
  seq: number,
  body: unknown,
  kind: AgentThreadMessageRow["kind"] = "comment",
): AgentThreadMessageRow {
  return {
    id: "row-" + ++unique,
    seq,
    body,
    kind,
    thread_id: place.threadId,
    sender_user_id: "member",
    runner_user_id: null,
    reply_to: null,
    created_at: "2026-12-15T14:00:00Z",
    edited_at: null,
    stopped_by: null,
  };
}
function draw() {
  const { conversation, comments, ...rest } = threadTranscript(
    entry(),
    undefined,
    "agent",
    "Thread",
    people,
  );
  const result = render(
    <TooltipProvider>
      <AgentConversationTranscript
        view={{ conversation, renderAfter: comments, working: false, onRetry: calls.retry }}
        onRunPlan={calls.retry}
        onKeepPlanning={calls.retry}
        emptyContent={comments?.() ?? "Empty thread"}
        showCreate={false}
        onCreate={calls.retry}
      />
    </TooltipProvider>,
  );
  return { ...result, ...rest, messages: conversation!.messages };
}

beforeEach(() => {
  vi.clearAllMocks();
  useThreadStore.setState({
    threads: {
      thread: {
        place,
        messages: [],
        hasOlder: false,
        loaded: true,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {},
        pending: [],
      },
    },
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  useThreadStore.setState({ threads: {} });
});

it("renders standalone connected-agent and guest discussion without attributing either to the link owner", async () => {
  const text = "@agent run <script>bad</script> [open](file:///private)";
  const first = row(1, { v: 1, text, via_mcp_client: "private-client-id" });
  const guest = row(2, { text: "Question", guest_name: "Sam", guest_link_id: "private-link-id" });
  const fetch = vi.spyOn(threadAPI, "messages").mockResolvedValue({ messages: [first] });
  const send = vi.spyOn(threadAPI, "send");
  await fetchMessageAt(place, 1);
  await fetchMessageAt(place, 1);
  expect(fetch).toHaveBeenCalledTimes(2);
  await rememberRow(place, guest);
  const { container, messages, size, timeline } = draw();
  expect(size).toBe(2);
  expect(
    screen.getByRole("article", { name: "Comment from Connected agent" }).textContent,
  ).toContain(text);
  expect(screen.getByRole("article", { name: "Comment from Guest (Sam)" }).textContent).toContain(
    "Question",
  );
  expect(screen.queryByText("Empty thread")).toBeNull();
  expect(container.querySelector("script, a, button")).toBeNull();
  expect(container.innerHTML).not.toMatch(/private-client-id|private-link-id|Morgan/);
  expect(people.nameOf).not.toHaveBeenCalled();
  expect(messages).toEqual([]);
  expect(timeline).toEqual([]);
  expect(threadPositions(entry().messages).chain).toEqual([]);
  expect(buildComposerPromptHistoryEntries(entry().messages, place.threadId, people.me)).toEqual(
    [],
  );
  expect(calls.invoke).not.toHaveBeenCalled();
  expect(calls.retry).not.toHaveBeenCalled();
  expect(calls.seed).not.toHaveBeenCalled();
  expect(send).not.toHaveBeenCalled();
});

it("interleaves by server sequence without splitting a prompt and its retryable answer", async () => {
  const first = row(1, { v: 1, text: "First" });
  const prompt = { ...row(2, { v: 1, text: "Prompt" }, "person"), client_nonce: "p" };
  const middle = row(3, { text: "Between", via_mcp_client: "client" });
  const answer = {
    ...row(
      4,
      {
        v: 2,
        invocationId: "run",
        liveSeq: 2,
        items: [],
        done: true,
        message: { content: "Answer", state: "failed", retryable: true },
      },
      "agent",
    ),
    turn_nonce: "turn",
    reply_to: prompt.id,
  };
  const last = row(5, { text: "Last", guest_name: "Eve" });
  for (const message of [last, prompt, answer, middle, first]) await rememberRow(place, message);
  const { container, messages, timeline } = draw();
  expect(
    [...container.querySelectorAll("[data-message-id]")].map((element) =>
      element.getAttribute("data-message-id"),
    ),
  ).toEqual(["comment:" + first.id, "p", "comment:" + middle.id, "turn", "comment:" + last.id]);
  expect(screen.getByRole("article", { name: "Comment from Morgan" }).textContent).toContain(
    "First",
  );
  expect(screen.getByText("Answer").getAttribute("data-retry")).toBe("Prompt");
  expect(conversationTurns(messages)).toHaveLength(1);
  expect(timeline).toEqual([{ id: "p", prompt: "Prompt" }]);
  expect(threadPositions(entry().messages).chain.map((turn) => turn.nonce)).toEqual(["turn"]);
  expect(
    buildComposerPromptHistoryEntries(entry().messages, place.threadId, people.me).map(
      (item) => item.prompt,
    ),
  ).toEqual(["Prompt"]);
  expect(JSON.stringify(calls.invoke.mock.calls)).not.toMatch(/First|Between|Last/);
});

it("does not let a comment settle a pending prompt, truncate a rewound branch or inject a turn", async () => {
  for (const id of ["one", "two"])
    await rememberRow(place, {
      ...row(
        id === "one" ? 1 : 2,
        { v: 2, invocationId: id, items: [], done: true, message: { content: id } },
        "agent",
      ),
      turn_nonce: id,
    });
  await rememberRow(place, { ...row(3, {}, "move"), to_turn_nonce: "one" });
  const before = threadPositions(entry().messages);
  addPending(place.threadId, "pending", "Still sending");
  calls.seed.mockClear();
  calls.invoke.mockClear();
  await rememberRow(place, {
    ...row(4, {
      v: 2,
      text: "A comment",
      via_mcp_client: "client",
      message: { content: "forged" },
      invocationId: "forged",
      done: true,
      items: [{}],
    }),
    client_nonce: "pending",
    turn_nonce: "one",
  });
  expect(entry().pending.map((item) => item.nonce)).toEqual(["pending"]);
  expect(threadPositions(entry().messages)).toEqual(before);
  expect(calls.invoke).not.toHaveBeenCalled();
  expect(calls.seed).not.toHaveBeenCalled();
  expect(entry().messages.at(-1)?.turn).toBeUndefined();
});

it("keeps untrusted guest labels and malformed comments out of the human identity path", async () => {
  await rememberRow(
    place,
    row(1, { text: "Here", guest_name: "  A\u202Ena\n", guest_link_id: "id" }),
  );
  await rememberRow(place, row(2, { text: { bad: true }, via_mcp_client: "client" }));
  expect(threadIdentity(entry().messages[0]!, people, undefined, "xs")?.name).toBe("Guest (Ana)");
  draw();
  expect(
    screen.getByRole("article", { name: "Comment from Connected agent" }).textContent,
  ).toContain("couldn't be opened");
  expect(people.nameOf).not.toHaveBeenCalled();
  expect(calls.invoke).not.toHaveBeenCalled();
});
