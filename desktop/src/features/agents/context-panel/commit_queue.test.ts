import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  clearCommitQueue,
  enqueueCommit,
  getCommitQueue,
  removeQueuedCommit,
  reorderQueuedCommit,
  runCommitQueue,
} from "./commit_queue";

const mocks = vi.hoisted(() => ({
  commitAndPush: vi.fn(),
  checkoutChanged: vi.fn(),
}));

vi.mock("./repository_forge_api", () => ({
  repositoryForgeAPI: { commitAndPush: mocks.commitAndPush },
}));
vi.mock("@/shared/lib/checkout_updates", () => ({
  checkoutChanged: mocks.checkoutChanged,
}));

const scope = "global-scope";
const repo = "/Users/dev/project";

beforeEach(() => {
  vi.clearAllMocks();
  clearCommitQueue(scope, repo);
});

describe("commit_queue", () => {
  it("enqueues, reorders, removes, and executes commits in FIFO order", async () => {
    const first = enqueueCommit(scope, repo, { message: "feat: first", signed: true });
    const second = enqueueCommit(scope, repo, {
      message: "feat: second",
      selection: "staged",
      pushAfter: true,
    });
    const third = enqueueCommit(scope, repo, { message: "chore: drop" });

    removeQueuedCommit(scope, repo, third.id);
    reorderQueuedCommit(scope, repo, 1, 0);
    expect(getCommitQueue(scope, repo).map((i) => i.id)).toEqual([second.id, first.id]);

    mocks.commitAndPush.mockResolvedValue("ok");
    const result = await runCommitQueue(scope, repo);

    expect(result.committedIds).toEqual([second.id, first.id]);
    expect(result.remaining).toEqual([]);
    expect(mocks.commitAndPush).toHaveBeenNthCalledWith(
      1,
      repo,
      "feat: second",
      true,
      "staged",
      undefined,
    );
    expect(mocks.commitAndPush).toHaveBeenNthCalledWith(
      2,
      repo,
      "feat: first",
      false,
      undefined,
      true,
    );
    expect(mocks.checkoutChanged).toHaveBeenCalledWith(repo);
  });

  it("stops on the first failure and preserves remaining queued commits with error details", async () => {
    const a = enqueueCommit(scope, repo, { message: "feat: a" });
    const b = enqueueCommit(scope, repo, { message: "feat: b", signed: true });
    const c = enqueueCommit(scope, repo, { message: "feat: c" });

    mocks.commitAndPush
      .mockResolvedValueOnce("ok")
      .mockRejectedValueOnce(new Error("gpg signing failed"));

    const result = await runCommitQueue(scope, repo);
    expect(result.committedIds).toEqual([a.id]);
    expect(result.failedId).toBe(b.id);
    expect(result.error).toBe("gpg signing failed");
    expect(result.remaining.map((r) => r.id)).toEqual([b.id, c.id]);
    expect(result.remaining[0].error).toBe("gpg signing failed");
    expect(getCommitQueue(scope, repo).map((r) => r.id)).toEqual([b.id, c.id]);
  });
});
