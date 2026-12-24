import { beforeEach, expect, it, vi } from "vitest";
import { getAgentReview, useAgentReviewStore } from "@misty/work/project/agent_review_store";
import { createOpenDocuments, documentPath } from "@misty/work/project/open_documents";
import { followRuns } from "@misty/work/project/run_follower";

const ROOT = "device:mac:/project";
const FILE = documentPath(ROOT, "a.ts");
const STEP = {
  id: "s1",
  type: "tool",
  name: "Edit",
  status: "completed",
  input: { file_path: "/project/a.ts" },
};

function setup(before: string) {
  const disk = { text: "old\n" };
  const documents = createOpenDocuments({
    access: () =>
      ({
        readFile: async () => ({ kind: "text", text: disk.text, revision: disk.text }),
        listDir: async () => [{ name: "a.ts" }],
      }) as never,
    versions: async () => ({
      folder: ROOT,
      path: "/project",
      began: Date.now() + 1,
      files: [{ path: "a.ts", state: "text", text: before }],
      changed: ["a.ts"],
    }),
    keep: () => {},
  });
  documents.edits.startHearing();
  return { disk, documents };
}

beforeEach(() => useAgentReviewStore.setState({ reviews: new Map() }));

it("reviews an edit that an open file already shows", async () => {
  const { disk, documents } = setup("old\n");
  disk.text = "new\n";
  await documents.open(ROOT, "a.ts");
  documents.edits.stepsElsewhere(ROOT, [{ runId: "r", item: STEP }]);
  await vi.waitFor(() => expect(getAgentReview(FILE)).toBeDefined());
  expect(getAgentReview(FILE)).toMatchObject({ base: "old\n", text: "new\n" });
});

it("leaves out a file the run didn't change", async () => {
  const { documents } = setup("old\n");
  await documents.open(ROOT, "a.ts");
  documents.edits.stepsElsewhere(ROOT, [{ runId: "r", item: STEP }]);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(getAgentReview(FILE)).toBeUndefined();
});

it("goes on from where it stopped, and says how far it is", async () => {
  const stop = new AbortController();
  const reached: string[] = [];
  const asked: (string | undefined)[] = [];
  const waitForRuns = async (after?: string) => {
    asked.push(after);
    if (asked.length === 2) stop.abort();
    return { cursor: `c${asked.length + 7}`, steps: [], missed: false };
  };
  const listener = { heard: vi.fn(), missed: vi.fn(), reached: (at: string) => reached.push(at) };
  const following = followRuns({ waitForRuns }, async () => {}, listener, stop.signal, "c7");
  setTimeout(() => stop.abort(), 100);
  await following;
  expect(asked[0]).toBe("c7");
  expect(reached[0]).toBe("c8");
});
