import { renderHook } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { useThreadSubmit } from "./use_thread_submit";

const world = vi.hoisted(() => ({
  store: { accountId: "me", query: "", queryScope: "", threadDrafts: {} as Record<string, string> },
  generation: 1,
  replies: {} as Record<string, object>,
  picked: "mac",
  send: vi.fn(),
  steer: vi.fn(),
  runId: vi.fn(),
  answer: vi.fn(),
}));

vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: {
    getState: () => world.store,
    setState: (patch: object) => Object.assign(world.store, patch),
  },
}));
vi.mock("@/features/agents/conversations/composer/draft_attachments", () => ({
  useMistyDraftAttachments: {
    getState: () => ({ generation: world.generation, replies: world.replies, drafts: {} }),
  },
}));
vi.mock("./channel_hosting", () => ({
  useChannelDevicesStore: {
    getState: () => ({ pickedByChannel: { channel: world.picked }, byChannel: {} }),
  },
  resolveChannelDevice: vi.fn(),
}));
vi.mock("./thread_store", () => ({ useThreadStore: { getState: () => ({ threads: {} }) } }));
vi.mock("./thread_runner", () => ({
  sendThreadMessage: world.send,
  steerThreadTurn: world.steer,
  runningRunId: world.runId,
}));
vi.mock("./thread_answers", () => ({ answerThreadApproval: world.answer }));

const place = {
  spaceId: "space",
  channelId: "channel",
  threadId: "thread",
  agentId: "agent",
  projectId: "",
};
const scope = JSON.stringify(["me", "space", "channel", "thread"]);
type Target = Parameters<typeof useThreadSubmit>[0];

function draft(query: string, key = scope) {
  world.store.query = query;
  world.store.queryScope = query ? key : "";
  if (query) world.store.threadDrafts[key] = query;
  else delete world.store.threadDrafts[key];
}

function mount(extra: Partial<Target> = {}) {
  const props: Target = {
    accountId: "me",
    place,
    agentId: place.agentId,
    canSend: true,
    hasFiles: false,
    reply: undefined,
    clearDraft: vi.fn(() => draft("")),
    setReply: vi.fn(),
    reportError: vi.fn(),
    ...extra,
  };
  return {
    props,
    ...renderHook((input: Target) => useThreadSubmit(input), { initialProps: props }),
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  world.store.accountId = "me";
  world.store.threadDrafts = {};
  world.generation = 1;
  world.replies = {};
  world.picked = "mac";
  draft("draft");
  world.steer.mockResolvedValue(false);
  world.runId.mockReturnValue("active");
});

it("queues the requested private follow-up without steering the current turn", async () => {
  world.steer.mockResolvedValue(true);
  const { result } = mount({ queueRun: "active", reply: { text: "earlier", mine: false } });
  await result.current(undefined, "active");
  expect(world.runId).toHaveBeenCalledWith("thread");
  expect(world.steer).not.toHaveBeenCalled();
  expect(world.send).toHaveBeenCalledWith(
    place,
    "agent",
    "> earlier\n\ndraft",
    expect.objectContaining({ targetDeviceId: "mac" }),
  );
  expect(world.store.query).toBe("");
});

it("preserves the draft when the run changes or the queue no longer applies", async () => {
  const { result, props, rerender } = mount({ queueRun: "active" });
  world.runId.mockReturnValue("other");
  await result.current(undefined, "active");
  world.runId.mockReturnValue("active");
  rerender({ ...props, deny: { run: "active", request: "approval" } });
  await result.current(undefined, "active");
  rerender({ ...props, queueRun: undefined });
  await result.current(undefined, "active");
  expect(props.reportError).toHaveBeenCalledTimes(3);
  expect(world.answer).not.toHaveBeenCalled();
  expect(world.send).not.toHaveBeenCalled();
  expect(world.steer).not.toHaveBeenCalled();
  expect(world.store.query).toBe("draft");
});

it("uses the original queue nonce on a retry even if steering becomes available", async () => {
  const { result } = mount({ queueRun: "active" });
  world.send.mockRejectedValueOnce("Temporary failure");
  await result.current(undefined, "active");
  expect(world.store.query).toBe("draft");
  world.steer.mockResolvedValue(true);
  await result.current();
  expect(world.send).toHaveBeenCalledTimes(2);
  expect(world.send.mock.calls[0][3].nonce).toBe(world.send.mock.calls[1][3].nonce);
  expect(world.steer).not.toHaveBeenCalled();
});

it("restores the prompt and quote after a failed send and retries the original delivery", async () => {
  const { props, result } = mount({ reply: { text: "quoted", mine: true } });
  world.send.mockRejectedValueOnce(new Error("Offline"));
  await result.current();
  expect(world.store.threadDrafts[scope]).toBe("draft");
  expect(props.setReply).toHaveBeenCalledWith("quoted", true);
  expect(props.reportError).toHaveBeenLastCalledWith("Offline");
  await result.current();
  const nonce = world.send.mock.calls[0]?.[3].nonce;
  expect(nonce).toMatch(/^msg_/);
  expect(world.send).toHaveBeenCalledTimes(2);
  expect(world.send).toHaveBeenLastCalledWith(place, "agent", "> quoted\n\ndraft", {
    nonce,
    targetDeviceId: "mac",
  });
  expect(world.steer).toHaveBeenCalledTimes(1);
  expect(world.store.threadDrafts[scope]).toBeUndefined();
});

it("runs an explicitly approved plan across a re-render without touching an unrelated draft", async () => {
  const { props, result, rerender } = mount({ reply: { text: "quoted", mine: false } });
  const onRun = result.current;
  rerender({ ...props });
  await onRun("Run plan");
  expect(world.send).toHaveBeenCalledWith(place, "agent", "Run plan", expect.anything());
  expect(world.store.threadDrafts[scope]).toBe("draft");
  expect(props.clearDraft).not.toHaveBeenCalled();
  expect(props.setReply).not.toHaveBeenCalled();
});

it("never overwrites newer edits with a failed delivery", async () => {
  const { props, result } = mount({ reply: { text: "quoted", mine: true } });
  world.send.mockImplementationOnce(async () => {
    draft("newer");
    throw new Error("Offline");
  });
  await result.current();
  expect(world.store.query).toBe("newer");
  expect(world.store.threadDrafts[scope]).toBe("newer");
  expect(props.setReply).not.toHaveBeenCalled();
});

it("captures the selected host and ignores a second submission while steering", async () => {
  const { result } = mount();
  const pending = result.current();
  world.picked = "other";
  await Promise.all([pending, result.current("draft")]);
  expect(world.steer).toHaveBeenCalledTimes(1);
  expect(world.send).toHaveBeenCalledTimes(1);
  expect(world.send).toHaveBeenCalledWith(
    place,
    "agent",
    "draft",
    expect.objectContaining({ targetDeviceId: "mac" }),
  );
});

it("cancels a late steer fallback on a thread switch and keeps the original draft scoped", async () => {
  const { props, result, rerender } = mount({ reply: { text: "quoted", mine: true } });
  const pending = result.current();
  rerender({ ...props, place: { ...place, threadId: "other" } });
  draft("other draft", "other");
  await pending;
  expect(world.send).not.toHaveBeenCalled();
  expect(world.store.query).toBe("other draft");
  expect(world.store.threadDrafts[scope]).toBe("> quoted\n\ndraft");
  expect(props.setReply).not.toHaveBeenCalled();
});

it("does not send or restore a draft from an earlier login", async () => {
  const { result } = mount();
  const pending = result.current();
  world.generation += 1;
  await pending;
  expect(world.send).not.toHaveBeenCalled();
  expect(world.store.threadDrafts).toEqual({});
});

it("never treats retries as a decision and submits a denial note only once", async () => {
  const { result, props } = mount({ deny: { run: "run", request: "turn" } });
  await result.current("retry");
  expect(world.answer).not.toHaveBeenCalled();
  expect(props.reportError).toHaveBeenCalledWith(expect.stringContaining("approval"));
  await result.current();
  draft("next");
  await result.current();
  expect(world.answer).toHaveBeenCalledTimes(1);
  expect(world.answer).toHaveBeenCalledWith(place, "run", "turn", {
    decision: "deny_with_note",
    note: "draft",
  });
  expect(world.store.query).toBe("next");
  expect(world.send).not.toHaveBeenCalled();
});

it("keeps unsendable files and read-only drafts intact", async () => {
  const { result, props, rerender } = mount({ hasFiles: true });
  await result.current();
  rerender({ ...props, hasFiles: false, canSend: false });
  await result.current();
  expect(props.clearDraft).not.toHaveBeenCalled();
  expect(world.send).not.toHaveBeenCalled();
  expect(world.steer).not.toHaveBeenCalled();
});

it("keeps citation context local through a failed delivery and restores the source link", async () => {
  const source = {
    messageId: "message",
    segment: "part",
    selector: { start: 7, end: 13, text: "quoted", prefix: "private", suffix: "context" },
  };
  const quotes = [{ text: "quoted", mine: false, source }];
  const { props, result } = mount({ reply: { text: "quoted", mine: false, quotes } });
  world.send.mockRejectedValueOnce(new Error("Offline"));
  await result.current();
  expect(world.send).toHaveBeenCalledWith(place, "agent", "> quoted\n\ndraft", expect.anything());
  expect(props.setReply).toHaveBeenCalledWith("quoted", false, quotes);
  expect(world.store.threadDrafts[scope]).toBe("draft");
});

it("sends comments outside their quoted excerpts and restores both in an unmounted pane", async () => {
  const source = {
    messageId: "message",
    segment: "part",
    selector: { start: 7, end: 13, text: "quoted", prefix: "private", suffix: "context" },
  };
  const quotes = [
    { text: "first", mine: true },
    { text: "quoted", mine: false, source, comment: "check this" },
  ];
  const reply = { text: "first\n\nquoted", mine: false, quotes };
  const { props, result, unmount } = mount({ reply });
  world.send.mockImplementationOnce(async () => {
    unmount();
    draft("other", "next-thread");
    throw new Error("Offline");
  });
  await result.current();
  expect(world.send).toHaveBeenCalledWith(
    place,
    "agent",
    "> first\n\n> quoted\n\ncheck this\n\ndraft",
    expect.anything(),
  );
  expect(world.store.query).toBe("other");
  expect(world.store.threadDrafts[scope]).toBe("draft");
  expect(props.setReply).toHaveBeenCalledWith(reply.text, false, quotes);
});

it("preserves a new excerpt selected while delivery was in flight", async () => {
  const { props, result } = mount();
  world.send.mockImplementationOnce(async () => {
    world.replies[scope] = { text: "new excerpt", mine: false };
    throw new Error("Offline");
  });
  await result.current();
  expect(world.store.threadDrafts[scope]).toBeUndefined();
  expect(props.setReply).not.toHaveBeenCalled();
});
