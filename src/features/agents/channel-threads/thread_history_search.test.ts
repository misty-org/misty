import { describe, expect, it, vi } from "vitest";
import { bindThreadWorktree, registerThreadFork } from "./thread_orchestration";
import {
  batchThreadMetadata,
  getFullThreadDiff,
  getTurnDiff,
  indexSettledMessages,
  recordTurnCheckpoint,
  searchIndexedTranscripts,
  searchThreadStream,
} from "./thread_history_search";

describe("thread_history_search", () => {
  it("computes arbitrary turn-range and full-thread checkpoint diffs", async () => {
    const scope = "acct:default:win:hist-1";
    recordTurnCheckpoint(scope, "t-1", "turn-1", "sha-100");
    recordTurnCheckpoint(scope, "t-1", "turn-2", "sha-200");
    recordTurnCheckpoint(scope, "t-1", "turn-3", "sha-300");

    const readDiff = vi.fn(async (from: string, to: string) => `${from}..${to}`);
    expect(
      await getTurnDiff({
        scope,
        threadId: "t-1",
        fromTurnId: "turn-1",
        toTurnId: "turn-2",
        readDiff,
      }),
    ).toBe("sha-100..sha-200");
    expect(await getFullThreadDiff({ scope, threadId: "t-1", readDiff })).toBe("sha-100..sha-300");
    expect(
      await getTurnDiff({
        scope,
        threadId: "t-1",
        fromTurnId: "missing",
        toTurnId: "turn-2",
        readDiff,
      }),
    ).toBeNull();
  });

  it("searches indexed settled transcripts first, then streams unloaded threads progressively", async () => {
    const scope = "acct:default:win:hist-2";
    indexSettledMessages(scope, "t-1", "Auth refactor", [
      { id: "m-1", seq: 1, body: { text: "Updated OAuth PKCE flow" } },
    ]);

    expect(searchIndexedTranscripts(scope, "pkce")).toHaveLength(1);

    const fetchMessages = vi.fn(async (threadId: string) => {
      if (threadId === "t-1") {
        return [{ id: "m-1", seq: 1, body: { text: "Updated OAuth PKCE flow" } }];
      }
      return [{ id: "m-2", seq: 1, body: { text: "Added PKCE verifier tests" } }];
    });

    const hits = [];
    for await (const hit of searchThreadStream({
      scope,
      query: "PKCE",
      threads: [
        { id: "t-1", title: "Auth refactor" },
        { id: "t-2", title: "Test coverage" },
      ],
      fetchMessages,
    })) {
      hits.push(hit);
    }

    expect(hits.map((h) => [h.threadId, h.messageId, h.source])).toEqual([
      ["t-1", "m-1", "indexed"],
      ["t-2", "m-2", "fetched"],
    ]);
  });

  it("batches thread metadata with worktree and family parent lookup", () => {
    const scope = "acct:default:win:hist-3";
    registerThreadFork(scope, "t-parent", "t-child");
    bindThreadWorktree(scope, {
      threadId: "t-child",
      channelId: "ch-1",
      spaceId: "sp-1",
      worktreePath: "/work/repo/wt-1",
      title: "Child thread",
    });

    const loaded = new Map([
      ["t-parent", { id: "t-parent", title: "Parent thread", updated_at: "2026-12-17T01:00:00Z" }],
    ]);

    expect(batchThreadMetadata(scope, ["t-parent", "t-child", "t-parent"], loaded)).toEqual([
      {
        id: "t-parent",
        title: "Parent thread",
        parentId: null,
        updatedAt: "2026-12-17T01:00:00Z",
      },
      {
        id: "t-child",
        title: "Child thread",
        worktreePath: "/work/repo/wt-1",
        parentId: "t-parent",
        updatedAt: "",
      },
    ]);
  });
});
