// @vitest-environment node
// T3 Code ProjectionStore.test.ts backward-page vectors (3230a8a3,
// MIT © 2026 T3 Tools Inc.) with the Misty authorization and storage boundaries.
import { beforeEach, expect, it, vi } from "vitest";
import { readEarlierHandoff, saveHandoffDraft } from "./handoff_page";
import type { HandoffDraft, HandoffTarget } from "./portable_handoff";

const host = vi.hoisted(() => ({
  read: vi.fn(),
  access: vi.fn(),
  invoke: vi.fn(),
  account: "me",
  profile: "profile",
  generation: 1,
}));
vi.mock("./thread_api", () => ({ threadAPI: { messages: host.read } }));
vi.mock("./portable_handoff", () => ({ verifyHandoffSource: host.access }));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => host.account,
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: host.profile }),
  spaceWindow: () => ({ spaceId: "space" }),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: vi.fn() }));

const row = (seq: number) => ({
  seq,
  id: "row" + seq,
  thread_id: "thread",
  kind: "person",
  sender_user_id: "me",
  body: { v: 1, text: "Prompt " + seq },
});
const review = {
  input: { accountId: "me", place: { spaceId: "space", threadId: "thread", channelId: "chat" } },
  opened: [{ row: row(100), nonce: "latest", text: "Later task" }],
  hasOlder: true,
  verify: vi.fn(),
} as unknown as HandoffDraft;
const target = { name: "Model", verifyOwner: vi.fn() } as unknown as HandoffTarget;
const signal = () => new AbortController().signal;
beforeEach(() => {
  vi.resetAllMocks();
  host.account = "me";
  host.generation = 1;
  host.profile = "profile";
});
it("loads earlier pages from the exclusive cursor, restores order, and leaves the original source alone", async () => {
  const original = JSON.stringify(review);
  const s = signal();
  host.read.mockResolvedValueOnce({ messages: Array.from({ length: 50 }, (_, i) => row(99 - i)) });
  const expanded = await readEarlierHandoff(review, s);
  expect(host.read).toHaveBeenCalledWith("space", "chat", "thread", 100, 50, undefined, s);
  expect(expanded.hasOlder).toBe(true);
  expect(expanded.messages[0].text).toBe("Prompt 50");
  expect(expanded.messages.at(-1)?.text).toBe("Later task");
  host.read.mockResolvedValueOnce({ messages: [row(49)] });
  const old = await readEarlierHandoff(expanded, s);
  expect(host.read).toHaveBeenLastCalledWith("space", "chat", "thread", 50, 50, undefined, s);
  expect(old.hasOlder).toBe(false);
  expect(old.messages).toHaveLength(52);
  expect(JSON.stringify(review)).toBe(original);
  expect(host.invoke).not.toHaveBeenCalled();
});
it.each([
  { sender_user_id: "other" },
  { runner_user_id: "other" },
  { thread_id: "other" },
  { seq: 100 },
  { seq: 0 },
  { id: "row100" },
])("refuses an out-of-scope page %o", async (change) => {
  host.read.mockResolvedValue({ messages: [{ ...row(12), ...change }] });
  await expect(readEarlierHandoff(review, signal())).rejects.toThrow(/do not match/);
});
it("discards late pages and never starts a read after membership was revoked", async () => {
  const controller = new AbortController();
  host.read.mockImplementation(() => {
    controller.abort();
    return { messages: [row(2)] };
  });
  await expect(readEarlierHandoff(review, controller.signal)).rejects.toThrow();
  host.access.mockRejectedValueOnce(Error("Membership revoked"));
  await expect(readEarlierHandoff(review, signal())).rejects.toThrow(/revoked/);
  expect(host.read).toHaveBeenCalledOnce();
});
it.each(["", "Result"])(
  "saves a new text-only record through the scoped draft API with answer %s",
  async (answer) => {
    const text = answer ? "Reviewed\n\n[Previous response from Model]\nResult" : "Reviewed";
    host.invoke.mockResolvedValue({
      id: crypto.randomUUID(),
      revision: crypto.randomUUID(),
      text,
      savedAt: 123,
    });
    await saveHandoffDraft(review, target, "Reviewed", answer, signal());
    expect(host.invoke).toHaveBeenCalledExactlyOnceWith("agent_local_drafts", {
      owner: { account: "me", profile: "profile", spaceId: "space" },
      operation: { action: "create", text },
    });
    expect(host.read).not.toHaveBeenCalled();
  },
);
it("refuses late draft saves after profile changes and preserves host-sensitive rejections", async () => {
  host.access.mockImplementationOnce(() => {
    host.profile = "other";
  });
  await expect(saveHandoffDraft(review, target, "Review", "", signal())).rejects.toThrow(
    /original/,
  );
  expect(host.invoke).not.toHaveBeenCalled();
  host.invoke.mockRejectedValueOnce(Error("DRAFT_SENSITIVE"));
  await expect(saveHandoffDraft(review, target, "Sensitive", "", signal())).rejects.toThrow(
    /credentials/,
  );
});
