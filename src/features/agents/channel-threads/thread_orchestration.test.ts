import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentThreadRow } from "./thread_types";
import {
  bindThreadWorktree,
  clearCommandCache,
  dispatchCommand,
  forceStopThread,
  forkThread,
  getThreadFamily,
  launchThread,
  recordThreadMerge,
  subscribeThread,
  threadsForWorktree,
  worktreeForThread,
} from "./thread_orchestration";

function makeThread(overrides: Partial<AgentThreadRow> = {}): AgentThreadRow {
  return {
    id: overrides.id ?? "t-1",
    space_id: "sp-1",
    conversation_id: "ch-1",
    maker_user_id: "alice",
    main: false,
    open: true,
    title: "Refactor auth",
    title_by: "alice",
    session_version: 1,
    last_seq: 4,
    read_seq: 4,
    lease_user_id: null,
    queued: 0,
    members: ["alice"],
    created_at: "2026-12-17T00:00:00Z",
    updated_at: "2026-12-17T00:00:00Z",
    ...overrides,
  };
}

describe("thread_orchestration", () => {
  beforeEach(() => {
    clearCommandCache();
  });

  it("deduplicates concurrent and replayed idempotent commands, but allows retry after failure", async () => {
    const run = vi.fn().mockResolvedValue("ok");
    const [a, b] = await Promise.all([
      dispatchCommand("cmd-1", run),
      dispatchCommand("cmd-1", run),
    ]);
    const c = await dispatchCommand("cmd-1", run);
    expect([a, b, c]).toEqual(["ok", "ok", "ok"]);
    expect(run).toHaveBeenCalledTimes(1);

    const flaky = vi
      .fn()
      .mockRejectedValueOnce(new Error("transient"))
      .mockResolvedValueOnce("recovered");
    await expect(dispatchCommand("cmd-2", flaky)).rejects.toThrow("transient");
    await expect(dispatchCommand("cmd-2", flaky)).resolves.toBe("recovered");
    expect(flaky).toHaveBeenCalledTimes(2);
  });

  it("launches or reuses threads and maintains inverse worktree lookup", async () => {
    const scope = "acct:default:win:orch-1";
    const createdRow = makeThread({ id: "t-created", title: "Fix parser" });
    const create = vi.fn().mockResolvedValue(createdRow);
    const sendInitial = vi.fn().mockResolvedValue(undefined);

    const first = await launchThread({
      scope,
      spaceId: "sp-1",
      channelId: "ch-1",
      worktreePath: "/work/repo/wt-a/",
      title: "Fix parser",
      initialPrompt: "Check edge cases",
      idempotencyKey: "k1",
      create,
      sendInitial,
    });
    expect(first.reused).toBe(false);
    expect(create).toHaveBeenCalledTimes(1);
    expect(sendInitial).toHaveBeenCalledWith("t-created", "Check edge cases");
    expect(worktreeForThread(scope, "t-created")?.worktreePath).toBe("/work/repo/wt-a");
    expect(threadsForWorktree(scope, "/work/repo/wt-a").map((t) => t.threadId)).toEqual([
      "t-created",
    ]);

    const second = await launchThread({
      scope,
      spaceId: "sp-1",
      channelId: "ch-1",
      worktreePath: "/work/repo/wt-a",
      reuse: true,
      existingThreads: [createdRow],
      create,
    });
    expect(second.reused).toBe(true);
    expect(second.thread.id).toBe("t-created");
    expect(create).toHaveBeenCalledTimes(1);
  });

  it("tracks durable thread families across forks and merge-back", async () => {
    const scope = "acct:default:win:orch-2";
    bindThreadWorktree(scope, {
      threadId: "t-root",
      channelId: "ch-1",
      spaceId: "sp-1",
      worktreePath: "/work/repo",
    });

    const childA = await forkThread({
      scope,
      spaceId: "sp-1",
      channelId: "ch-1",
      parentId: "t-root",
      title: "Child A",
      create: vi.fn().mockResolvedValue(makeThread({ id: "t-child-a", title: "Child A" })),
    });
    const childB = await forkThread({
      scope,
      spaceId: "sp-1",
      channelId: "ch-1",
      parentId: "t-root",
      title: "Child B",
      create: vi.fn().mockResolvedValue(makeThread({ id: "t-child-b", title: "Child B" })),
    });
    expect(worktreeForThread(scope, childA.id)?.worktreePath).toBe("/work/repo");

    const famA = getThreadFamily(scope, childA.id);
    expect(famA).toEqual({
      rootId: "t-root",
      parentId: "t-root",
      children: [],
      siblings: [childB.id],
      depth: 1,
    });
    expect(getThreadFamily(scope, "t-root").children).toEqual([childA.id, childB.id]);
    recordThreadMerge(scope, childA.id, "msg-summary-1");
  });

  it("deduplicates ordered stream events, detects gaps, and resumes from persisted cursor", () => {
    const scope = "acct:default:win:orch-3";
    let deliver!: (evt: { seq: number; value: string }) => void;
    const received: number[] = [];
    const gaps: Array<[number, number]> = [];
    const seenSince: number[] = [];

    const unsub1 = subscribeThread<{ seq: number; value: string }>({
      scope,
      streamKey: "thread:t-1",
      subscribe: (since, cb) => {
        seenSince.push(since);
        deliver = cb;
        return () => {};
      },
      onEvent: (evt) => received.push(evt.seq),
      onGap: (from, to) => gaps.push([from, to]),
    });

    deliver({ seq: 1, value: "a" });
    deliver({ seq: 1, value: "dup" });
    deliver({ seq: 4, value: "jump" });
    unsub1();

    expect(seenSince).toEqual([0]);
    expect(received).toEqual([1, 4]);
    expect(gaps).toEqual([[2, 3]]);

    const unsub2 = subscribeThread<{ seq: number; value: string }>({
      scope,
      streamKey: "thread:t-1",
      subscribe: (since, cb) => {
        seenSince.push(since);
        deliver = cb;
        return () => {};
      },
      onEvent: (evt) => received.push(evt.seq),
    });
    deliver({ seq: 4, value: "stale" });
    deliver({ seq: 5, value: "next" });
    unsub2();

    expect(seenSince).toEqual([0, 4]);
    expect(received).toEqual([1, 4, 5]);
  });

  it("returns explicit settlement outcomes for forceStopThread", async () => {
    expect(
      await forceStopThread({
        me: "",
        thread: makeThread({ lease_user_id: "alice" }),
        local: false,
      }),
    ).toBe("unauthorized");

    expect(
      await forceStopThread({
        me: "bob",
        thread: makeThread({ lease_user_id: "alice" }),
        local: false,
      }),
    ).toBe("unauthorized");

    expect(
      await forceStopThread({
        me: "alice",
        thread: makeThread({ lease_user_id: "alice" }),
        local: true,
        cancelLocal: async () => false,
      }),
    ).toBe("unconfirmed");

    expect(
      await forceStopThread({
        me: "alice",
        thread: makeThread({ lease_user_id: "alice" }),
        local: false,
        release: async () => {
          throw new Error("network");
        },
      }),
    ).toBe("failed");

    expect(
      await forceStopThread({
        me: "alice",
        thread: makeThread({ lease_user_id: "alice" }),
        local: true,
        cancelLocal: async () => true,
        release: async () => {},
      }),
    ).toBe("stopped");
  });
});
