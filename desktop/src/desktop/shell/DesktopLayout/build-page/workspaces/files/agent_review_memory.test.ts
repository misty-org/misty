import type { Item } from "@misty/work/turns/turn_item_types";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  agentChanged,
  finishAgentReview,
  getAgentReview,
  useAgentReviewStore,
} from "@misty/work/project/agent_review_store";
import { RemoteHostOfflineError } from "@/features/remote-projects";
import { undoAgentEdits, watchAgentEdits, watchRunsElsewhere } from "./agent_reviews";
import type { EditorOwner } from "./workspace_drafts";

interface Computer {
  online: boolean;
  disk: Map<string, string>;
  /** The files before each run. */
  before: Map<string, Map<string, string>>;
  steps: { runId: string; item: object | null }[];
}
// Other test files finish reviews in `/w`, and every window hears about that.
const world = vi.hoisted(() => ({
  computers: new Map<string, unknown>(),
  invoke: vi.fn(),
  back: new Set<(host: string) => void>(),
}));
const at = (host: string) => world.computers.get(host) as Computer;

/** `/kept/a.ts` on whichever computer the address names. */
function place(address: string) {
  const [, host = "", path = address] = /^((?:device|ssh):[^:]+):(.*)$/.exec(address) ?? [];
  const computer = at(host);
  if (!computer.online) throw new RemoteHostOfflineError(host);
  return { computer, relative: path.replace(/^\/kept\/?/, "") };
}

function versions(computer: Computer, runId: string, paths: string[], ended: boolean) {
  const before = computer.before.get(runId);
  if (!before) return null;
  const all = new Set([...before.keys(), ...computer.disk.keys()]);
  return {
    folder: "/kept",
    inside: "",
    age: 0,
    files: paths.map((path) =>
      before.has(path)
        ? { path, state: "text", text: before.get(path) }
        : { path, state: "absent" },
    ),
    changed: ended ? [...all].filter((path) => before.get(path) !== computer.disk.get(path)) : [],
  };
}

vi.mock("@/native/invoke", () => ({ invoke: world.invoke }));
vi.mock("@/features/app-windows", () => ({ setWorkspaceFileDirty: vi.fn() }));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => false,
  hasPendingChatEditsIn: () => false,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "me",
  onAgentAccountChange: () => () => {},
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: () => () => {},
}));
vi.mock("@/features/remote-projects", async (original) => ({
  ...(await original<object>()),
  onHostBack: (listener: (host: string) => void) => {
    world.back.add(listener);
    return () => world.back.delete(listener);
  },
  resolveProjectTarget: (_: unknown, _account: string, root: string) => ({ root, address: root }),
  createProjectAccess: ({ address }: { address: string }) => ({
    target: { root: "/kept" },
    async waitForRuns(after?: string) {
      const { computer } = place(address);
      const from = after === undefined ? computer.steps.length : Number(after);
      if (after !== undefined)
        for (let tries = 0; tries < 20 && computer.steps.length === from; tries++) {
          await new Promise((resolve) => setTimeout(resolve, 5));
          place(address);
        }
      const steps = computer.steps.slice(from);
      return { cursor: String(from + steps.length), steps, missed: false };
    },
    async runFiles(runId: string, paths: string[], ended: boolean) {
      return versions(place(address).computer, runId, paths, ended);
    },
  }),
}));

async function native(name: string, args: Record<string, unknown>) {
  if (name === "agent_run_file_versions")
    return versions(at(""), args.runId as string, args.paths as string[], args.ended as boolean);
  if (typeof args?.path !== "string") return undefined;
  const { computer, relative } = place(args.path);
  if (name === "project_read_file") {
    const text = computer.disk.get(relative);
    if (text === undefined) throw new Error("missing");
    return { kind: "text", text, size: text.length, mtimeMs: 0, truncated: false };
  }
  if (name === "project_write_file") computer.disk.set(relative, args.content as string);
  if (name === "project_list_dir")
    return [...computer.disk.keys()].map((entry) => ({ name: entry, isDir: false }));
  return undefined;
}

const KEY = "misty.agent-reviews:me";
const kept = () => Object.keys(JSON.parse(localStorage.getItem(KEY) ?? "{}") as object);
const saved = (...paths: string[]) => vi.waitFor(() => expect(kept().sort()).toEqual(paths));
const asked = () => world.invoke.mock.calls.map(([name]) => name as string);
let stop = () => {};
function reload() {
  stop();
  useAgentReviewStore.setState({ reviews: new Map() });
  world.invoke.mockClear();
  stop = watchAgentEdits();
}
const quiet = () => new Promise((resolve) => setTimeout(resolve, 60));

const ONE = "one\ntwo\nthree\nfour\nfive\n";
beforeEach(() => {
  localStorage.clear();
  world.back.clear();
  for (const host of ["", "device:mac", "ssh:box"]) {
    const disk = new Map([["a.ts", ONE]]);
    world.computers.set(host, {
      online: true,
      disk,
      before: new Map([["run", new Map(disk)]]),
      steps: [],
    } satisfies Computer);
  }
  world.invoke.mockReset().mockImplementation(native);
  stop = watchAgentEdits();
});
afterEach(() => {
  stop();
  useAgentReviewStore.setState({ reviews: new Map() });
});

/** What the agent on this computer did, as the recorder notes it. */
function edit(path: string, text: string | null, runId = "run") {
  const { disk } = at("");
  const before = disk.get(path) ?? null;
  if (text === null) disk.delete(path);
  else disk.set(path, text);
  agentChanged(`/kept/${path}`, before, text, { run: { runId } });
}

describe("after a reload", () => {
  it("brings a review back without what was already kept, and stores nothing of the file", async () => {
    edit("a.ts", "SECRET1\ntwo\nthree\nfour\nSECRET5\n");
    // The person kept the first edit.
    const base = "SECRET1\ntwo\nthree\nfour\nfive\n";
    const review = getAgentReview("/kept/a.ts")!;
    useAgentReviewStore.setState({ reviews: new Map([[review.path, { ...review, base }]]) });
    await saved("/kept/a.ts");
    expect(localStorage.getItem(KEY)).not.toMatch(/SECRET|two|three|four|five/);
    reload();
    await vi.waitFor(() =>
      expect(getAgentReview("/kept/a.ts")).toMatchObject({
        base,
        text: at("").disk.get("a.ts"),
        changes: 1,
      }),
    );
  });

  it("brings back new and deleted files, and edits of more than one run", async () => {
    at("").disk.set("b.ts", "b\n");
    at("").before.set("later", new Map(at("").disk));
    edit("a.ts", ONE.replace("one", "ONE"));
    edit("a.ts", at("").disk.get("a.ts")!.replace("five", "FIVE"), "later");
    edit("new.ts", "new\n");
    edit("b.ts", null, "later");
    await saved("/kept/a.ts", "/kept/b.ts", "/kept/new.ts");
    reload();
    await vi.waitFor(() => expect(useAgentReviewStore.getState().reviews.size).toBe(3));
    expect(getAgentReview("/kept/a.ts")).toMatchObject({ base: ONE, changes: 2 });
    expect(getAgentReview("/kept/new.ts")).toMatchObject({ base: null, text: "new\n" });
    expect(getAgentReview("/kept/b.ts")).toMatchObject({ base: "b\n", text: null });
  });

  it.each([
    ["the file is different now", () => at("").disk.set("a.ts", "somebody else's\n")],
    ["the file is gone", () => at("").disk.delete("a.ts")],
    ["the snapshot is gone", () => at("").before.clear()],
    ["the snapshot is another one", () => at("").before.set("run", new Map([["a.ts", "x\n"]]))],
  ])("drops a review for good when %s", async (_, change) => {
    edit("a.ts", ONE.replace("one", "ONE"));
    await saved("/kept/a.ts");
    change();
    reload();
    await saved();
    expect(getAgentReview("/kept/a.ts")).toBeUndefined();
  });

  it("brings back an edit asked for in the editor, with only the lines it replaced", async () => {
    // Nothing changed on disk until the person saves.
    const after = ONE.replace("two\nthree", "TWO");
    agentChanged("/kept/a.ts", ONE, after, { askedIn: "/kept" });
    at("").disk.set("a.ts", after);
    await saved("/kept/a.ts");
    const [review] = Object.values(JSON.parse(localStorage.getItem(KEY)!) as object);
    expect(review).toMatchObject({ lines: "two\nthree\n" });
    reload();
    await vi.waitFor(() =>
      expect(getAgentReview("/kept/a.ts")).toMatchObject({ base: ONE, text: after, changes: 1 }),
    );
    // An agent goes on with the same file, and both edits still come back.
    edit("a.ts", after.replace("five", "FIVE"), "later");
    await vi.waitFor(() => expect(localStorage.getItem(KEY)).toContain("later"));
    reload();
    await vi.waitFor(() => expect(getAgentReview("/kept/a.ts")).toMatchObject({ base: ONE }));
    finishAgentReview("/kept/a.ts");
    expect(localStorage.getItem(KEY)).toBeNull();
  });

  it("forgets a review the person finished", async () => {
    edit("a.ts", "x\n");
    await saved("/kept/a.ts");
    finishAgentReview("/kept/a.ts");
    expect(kept()).toEqual([]);
  });
});

describe.each(["device:mac", "ssh:box"])("a project on %s", (host) => {
  const root = `${host}:/kept`;
  const path = `${root}/a.ts`;
  const owner: EditorOwner = {
    account: "me",
    scope: "window",
    workspaceId: "workspace",
    viewId: "view",
    root,
  };
  const step = (status: string) =>
    at(host).steps.push({
      runId: "run",
      item: { id: "1", type: "tool", name: "Edit", input: { file_path: "/kept/a.ts" }, status },
    } satisfies { runId: string; item: Partial<Item> | object });

  async function agentEdits() {
    watchRunsElsewhere(root);
    await quiet();
    at(host).disk.set("a.ts", ONE.replace("one", "ONE"));
    step("running");
    step("completed");
    await vi.waitFor(() =>
      expect(getAgentReview(path)).toMatchObject({ base: ONE, runs: [{ runId: "run", root }] }),
    );
  }

  it("shows what an agent there did, and undoes it there", async () => {
    await agentEdits();
    expect(asked()).not.toContain("agent_run_file_versions");
    await undoAgentEdits(owner, "a.ts");
    expect(at(host).disk.get("a.ts")).toBe(ONE);
    expect(getAgentReview(path)).toBeUndefined();
    expect(at("").disk.get("a.ts")).toBe(ONE);
  });

  it("waits for that computer after a reload and never asks this one", async () => {
    await agentEdits();
    await saved(path);
    at(host).online = false;
    reload();
    watchRunsElsewhere(root);
    await quiet();
    expect(getAgentReview(path)).toBeUndefined();
    expect(kept()).toEqual([path]);
    expect(asked()).not.toContain("agent_run_file_versions");
    at(host).online = true;
    world.back.forEach((listener) => listener(host));
    await vi.waitFor(() => expect(getAgentReview(path)).toMatchObject({ base: ONE, changes: 1 }));
  });
});
