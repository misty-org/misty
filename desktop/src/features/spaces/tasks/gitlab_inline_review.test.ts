import { beforeEach, describe, expect, it, vi } from "vitest";
import { formatMultilineCommentBody, readGitLabFiles } from "./gitlab_inline_review";

const mocks = vi.hoisted(() => ({
  gitlabReviewFiles: vi.fn(),
  gitlabLineComment: vi.fn(),
}));

vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: {
    gitlabReviewFiles: mocks.gitlabReviewFiles,
    gitlabLineComment: mocks.gitlabLineComment,
  },
}));

const rev = "a".repeat(64);
const fileRev = "b".repeat(64);
const scope = {
  target: {
    folder: "/repo",
    account: "me",
    remote: "origin",
    number: 12,
    url: "https://gitlab.com/org/repo/-/merge_requests/12",
    headSha: "c".repeat(40),
  },
  verify: vi.fn(),
};

beforeEach(() => {
  vi.clearAllMocks();
  mocks.gitlabReviewFiles.mockResolvedValue({
    revision: rev,
    more: false,
    files: [
      {
        path: "src/app.ts",
        oldPath: "src/app.ts",
        patch: "@@ -1,2 +1,3 @@\n+const x = 1;",
        revision: fileRev,
      },
    ],
  });
});

describe("gitlab_inline_review", () => {
  it("formats multiline ranges and rejects invalid ranges", () => {
    expect(formatMultilineCommentBody("Nice", undefined, 10)).toBe("Nice");
    expect(formatMultilineCommentBody("Nice", 10, 10)).toBe("Nice");
    expect(formatMultilineCommentBody("Nice", 8, 12)).toBe("Lines 8-12\n\nNice");
    expect(() => formatMultilineCommentBody("Bad", 15, 10)).toThrow(/valid line range/i);
  });

  it("verifies pinned snapshot once per file and posts batch/multiline review comments", async () => {
    mocks.gitlabLineComment
      .mockResolvedValueOnce({ id: "1", threadId: "t1" })
      .mockRejectedValueOnce(new Error("rate limited"));

    const snapshot = await readGitLabFiles(
      scope as never,
      {
        refLabel: "MR !12",
        patch: "",
        files: [
          {
            path: "src/app.ts",
            added: 1,
            removed: 0,
            patch: "@@ -1,2 +1,3 @@\n+const x = 1;",
          },
        ],
      },
      () => true,
    );

    const res = await snapshot!.postBatch([
      { path: "src/app.ts", body: "Extract helper", left: false, startLine: 2, line: 5 },
      { path: "src/app.ts", body: "Add test", left: false, line: 9 },
    ]);

    expect(res.posted).toHaveLength(1);
    expect(res.failed).toHaveLength(1);
    expect(res.failed[0].error).toBe("rate limited");
    expect(mocks.gitlabLineComment).toHaveBeenNthCalledWith(1, scope.target, 1, {
      path: "src/app.ts",
      body: "Lines 2-5\n\nExtract helper",
      left: false,
      line: 5,
      revision: fileRev,
    });
  });
});
