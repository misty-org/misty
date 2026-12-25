import { act, cleanup, renderHook } from "@testing-library/react";
import type { AiInvocationEvent } from "@misty/work/runs/invocation_types";
import type { Item } from "@misty/work/turns/turn_item_types";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  finishAgentReview,
  getAgentReview,
  useAgentReviewStore,
} from "@misty/work/project/agent_review_store";
import {
  keepAgentEdits,
  refreshReviews,
  reviewsIn,
  undoAgentEdits,
  watchAgentEdits,
} from "./agent_reviews";
import { useWorkspaceDisk } from "./use_workspace_disk";
import { documentKey, editFile, useWorkspaceDrafts, type EditorOwner } from "./workspace_drafts";

const native = vi.hoisted(() => ({
  invoke: vi.fn(),
  watcher: undefined as ((runId: string, event: unknown) => void) | undefined,
}));
vi.mock("@/native/invoke", () => ({ invoke: native.invoke }));
vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: vi.fn(),
  useWorkspaceViewFocused: () => true,
}));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => false,
  hasPendingChatEditsIn: () => false,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "me",
  onAgentAccountChange: () => () => {},
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: (listener: (runId: string, event: unknown) => void) => {
    native.watcher = listener;
    return () => (native.watcher = undefined);
  },
}));

const owner: EditorOwner = {
  account: "me",
  scope: "window",
  workspaceId: "workspace",
  viewId: "view",
  root: "/w",
};
const disk = new Map<string, string>();
/** The files as they were when the run began. */
let snapshot = new Map<string, string>();
let began = 0;
let stop: () => void;

function command(name: string, args: Record<string, never>) {
  const at = (args as { path?: string }).path?.replace("/w/", "") ?? "";
  if (name === "project_read_file") {
    const text = disk.get(at);
    if (text === undefined) throw new Error("missing");
    return { kind: "text", text, size: text.length, mtimeMs: 0, truncated: false };
  }
  if (name === "project_write_file") {
    const { expected, content } = args as unknown as { expected: string; content: string };
    if (disk.get(at) !== expected) throw new Error("changed on disk");
    disk.set(at, content);
  }
  if (name === "project_list_dir") {
    const prefix = at === "/w" ? "" : `${at}/`;
    const names = new Map<string, boolean>();
    for (const path of disk.keys())
      if (path.startsWith(prefix)) {
        const [first, ...rest] = path.slice(prefix.length).split("/");
        names.set(first!, rest.length > 0);
      }
    return [...names].map(([entry, isDir]) => ({ name: entry, isDir, mutationRevision: "r" }));
  }
  if (name === "project_workspace_mutate") {
    const { request } = args as unknown as { request: { action: string; relative: string } };
    if (request.action === "trash") disk.delete(request.relative);
    if (request.action === "createFile") disk.set(request.relative, "");
  }
  if (name === "agent_run_file_versions") {
    const { paths, ended } = args as unknown as { paths: string[]; ended: boolean };
    const all = new Set([...disk.keys(), ...snapshot.keys()]);
    return {
      folder: "/w",
      inside: "",
      age: Date.now() - began,
      files: paths.map((path) =>
        snapshot.has(path)
          ? { path, state: "text", text: snapshot.get(path) }
          : { path, state: "absent" },
      ),
      changed: ended ? [...all].filter((path) => snapshot.get(path) !== disk.get(path)) : [],
    };
  }
  return undefined;
}

const event = (body: object) => body as unknown as AiInvocationEvent;
const settled = async (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));

async function send(item: object) {
  native.watcher?.(
    "run",
    event({
      type: "engine.items",
      output: { type: "item_upserted", data: { id: "step", ...item } as unknown as Item },
    }),
  );
  await settled();
}
const tool = (status: string, path: string, id = "step") =>
  send({ id, type: "tool", name: "Edit", input: { file_path: `/w/${path}` }, status });
const shell = (status: string, line: string) =>
  send({ id: line, type: "command", command: line, status });
async function end() {
  native.watcher?.("run", event({ type: "invocation.completed", payload: {} }));
  await settled();
}

async function agentWrites(path: string, text: string, id?: string) {
  await tool("running", path, id);
  disk.set(path, text);
  await tool("completed", path, id);
  await settled(1000);
}

async function openFile(path: string) {
  const hook = renderHook(() => useWorkspaceDisk(owner, path, () => {}));
  await settled();
  return hook;
}
const focus = async () => {
  window.dispatchEvent(new Event("focus"));
  await settled();
};
const draftOf = (path: string) =>
  useWorkspaceDrafts.getState().drafts.get(documentKey(owner, path));
const listed = () =>
  reviewsIn(useAgentReviewStore.getState().reviews, owner).map(({ relative }) => relative);

beforeEach(() => {
  vi.useFakeTimers();
  // Reviews kept from the test before would be rebuilt first, with hashing that real time decides.
  localStorage.clear();
  disk.clear();
  disk.set("a.ts", "one\ntwo\nthree\nfour\nfive\n");
  disk.set("src/b.ts", "b\n");
  snapshot = new Map(disk);
  native.invoke
    .mockReset()
    .mockImplementation(async (name: string, args: Record<string, never>) => command(name, args));
  stop = watchAgentEdits();
  began = Date.now();
});
afterEach(async () => {
  cleanup();
  await end();
  await settled(10_000);
  stop();
  for (const path of [...useAgentReviewStore.getState().reviews.keys()]) finishAgentReview(path);
  useWorkspaceDrafts.setState({ drafts: new Map() });
  vi.useRealTimers();
});

describe("what gets reviewed", () => {
  it("an agent's edit to an open file, with the count kept live", async () => {
    await openFile("a.ts");
    await agentWrites("a.ts", "ONE\ntwo\nthree\nfour\nfive\n");
    expect(getAgentReview("/w/a.ts")).toMatchObject({ base: snapshot.get("a.ts"), changes: 1 });
    await agentWrites("a.ts", "ONE\ntwo\nthree\nfour\nFIVE\n", "second");
    expect(getAgentReview("/w/a.ts")).toMatchObject({ base: snapshot.get("a.ts"), changes: 2 });
  });

  it("files nobody opened, new ones and deleted ones", async () => {
    await agentWrites("src/b.ts", "B\n");
    await agentWrites("src/new.ts", "new\n", "second");
    disk.delete("a.ts");
    await send({
      id: "third",
      type: "file_change",
      path: "a.ts",
      status: "completed",
      changes: [],
    });
    await settled(1000);
    expect(listed()).toEqual(["a.ts", "src/b.ts", "src/new.ts"]);
    expect(getAgentReview("/w/a.ts")).toMatchObject({ base: snapshot.get("a.ts"), text: null });
    expect(getAgentReview("/w/src/new.ts")).toMatchObject({ base: null, text: "new\n" });
  });

  it("an edit that was on disk before the run said it began", async () => {
    disk.set("src/b.ts", "B\n");
    await tool("completed", "src/b.ts");
    expect(getAgentReview("/w/src/b.ts")).toMatchObject({ base: "b\n", text: "B\n" });
  });

  it("what an agent's commands remove or write, but not what git or a formatter does", async () => {
    await openFile("a.ts");
    await shell("running", "cat > a.ts <<'EOF'\nx\nEOF");
    disk.set("a.ts", "x\n");
    await focus();
    await settled(10_000);
    await shell("completed", "cat > a.ts <<'EOF'\nx\nEOF");
    expect(getAgentReview("/w/a.ts")).toMatchObject({ base: snapshot.get("a.ts"), text: "x\n" });
    disk.set("c.ts", "formatted\n");
    disk.delete("src/b.ts");
    await shell("completed", "npx prettier --write c.ts");
    await shell("completed", "rm src/b.ts");
    await end();
    expect(listed()).toEqual(["a.ts", "src/b.ts"]);
  });

  it("nothing that git, a formatter or another app did, even while an agent runs", async () => {
    await openFile("a.ts");
    await shell("running", "git checkout main");
    disk.set("a.ts", "other branch\n");
    await focus();
    await shell("completed", "git checkout main");
    await settled(10_000);
    await end();
    expect(listed()).toEqual([]);
  });

  it("only what this window can tell apart when it opened during the run", async () => {
    began -= 60_000;
    disk.set("src/b.ts", "somebody's\n");
    await tool("completed", "src/b.ts");
    expect(listed()).toEqual([]);
    await agentWrites("a.ts", "x\n", "second");
    expect(getAgentReview("/w/a.ts")).toMatchObject({ base: snapshot.get("a.ts"), text: "x\n" });
  });

  it("nothing a failed step did", async () => {
    await tool("running", "a.ts");
    await tool("failed", "a.ts");
    expect(listed()).toEqual([]);
  });

  it("only the agent's part when git changed the file afterwards", async () => {
    await agentWrites("a.ts", "ONE\ntwo\nthree\nfour\nfive\n");
    disk.set("a.ts", "ONE\ntwo\nthree\nfour\nFIVE\n");
    await refreshReviews(owner, useAgentReviewStore.getState().reviews);
    expect(getAgentReview("/w/a.ts")).toMatchObject({
      base: "one\ntwo\nthree\nfour\nFIVE\n",
      changes: 1,
    });
  });
});

describe("undoing", () => {
  it("leaves what the person typed since, saved or not", async () => {
    await openFile("a.ts");
    editFile(owner, "a.ts", disk.get("a.ts")!, "one\ntwo\nthree\nfour\nfive\ntyped\n");
    await settled();
    await agentWrites("a.ts", "ONE\ntwo\nthree\nfour\nfive\n");
    expect(draftOf("a.ts")?.text).toBe("ONE\ntwo\nthree\nfour\nfive\ntyped\n");
    expect(getAgentReview("/w/a.ts")?.changes).toBe(1);
    await act(() => undoAgentEdits(owner, "a.ts"));
    expect(disk.get("a.ts")).toBe("one\ntwo\nthree\nfour\nfive\n");
    expect(draftOf("a.ts")?.text).toBe("one\ntwo\nthree\nfour\nfive\ntyped\n");
    expect(listed()).toEqual([]);
  });

  it("brings back a deleted file with its line endings and removes a new one", async () => {
    disk.set("src/b.ts", "b\r\nb\r\n");
    await tool("running", "src/b.ts");
    disk.delete("src/b.ts");
    await tool("completed", "src/b.ts");
    await agentWrites("new.ts", "new\n", "second");
    await undoAgentEdits(owner, "src/b.ts");
    await undoAgentEdits(owner, "new.ts");
    expect(disk.get("src/b.ts")).toBe("b\r\nb\r\n");
    expect(disk.has("new.ts")).toBe(false);
    expect(listed()).toEqual([]);
  });

  it("changes nothing when the edits are kept", async () => {
    await agentWrites("a.ts", "x\n");
    keepAgentEdits(owner, "a.ts");
    expect(disk.get("a.ts")).toBe("x\n");
    expect(listed()).toEqual([]);
  });
});
