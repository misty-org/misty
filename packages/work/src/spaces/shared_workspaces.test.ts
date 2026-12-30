import { describe, expect, it, vi } from "vitest";
import {
  createSharedWorkspacesApi,
  joiningSteps,
  mergeTurns,
  orderAfterMove,
  readReason,
  readStep,
  readSteps,
  stopWords,
  turnNote,
  turnTime,
  writeStep,
  writeSteps,
  type SharedTurn,
  type SharedWorkspace,
} from "./shared_workspaces";

const turn = (id: string, over: Partial<SharedTurn> = {}): SharedTurn => ({
  id,
  chat_id: "chat",
  user_id: "ana",
  device_id: "mac",
  engine_id: "claude",
  text: "Fix the tests",
  state: "queued",
  reason: "",
  position: 1,
  commit: "",
  change: 1,
  created_at: "2026-12-01T10:00:00Z",
  ...over,
});

const workspace = (over: Partial<SharedWorkspace> = {}): SharedWorkspace => ({
  id: "w",
  space_id: "s",
  name: "Shop",
  repo_url: "https://example.org/shop.git",
  base_branch: "main",
  branch: "misty/shared/shop",
  setup: [],
  setup_version: 2,
  engine_id: "claude",
  created_by: "ana",
  state: "active",
  stop_reason: "",
  stopped_by_turn: "",
  created_at: "2026-12-01T10:00:00Z",
  members: [],
  online: [],
  ...over,
});

describe("the server's shared workspaces", () => {
  it("asks for turns with only what was given", async () => {
    const request = vi.fn(async () => ({ turns: [turn("one")], has_more: true }));
    const api = createSharedWorkspacesApi(request as never);
    const page = await api.turns("s 1", "w", "c", { after_change: 0 });
    expect(request).toHaveBeenCalledWith(
      "/spaces/s%201/shared-workspaces/w/chats/c/turns?after_change=0",
    );
    expect(page.hasMore).toBe(true);
    expect(page.turns[0]).toMatchObject({ id: "one", reason: "", commit: "", turn: undefined });
    await api.turns("s", "w", "c");
    expect(request).toHaveBeenLastCalledWith("/spaces/s/shared-workspaces/w/chats/c/turns");
  });

  it("fills in what a workspace leaves out", async () => {
    const api = createSharedWorkspacesApi((async () => ({
      workspaces: [{ id: "w", space_id: "s", members: [{ user_id: "ana" }] }],
    })) as never);
    expect(await api.list("s")).toEqual([
      expect.objectContaining({
        setup: [],
        setup_version: 0,
        online: [],
        stop_reason: "",
        archived_at: undefined,
        members: [{ user_id: "ana", setup_version: 0, allow_teammate_answers: false }],
      }),
    ]);
  });
});

describe("why something stopped", () => {
  it("splits a reason into its code and its sentence", () => {
    expect(readReason("lost")).toEqual({ code: "lost", line: "" });
    expect(readReason("push_failed: No access: ask Ana.")).toEqual({
      code: "push_failed",
      line: "No access: ask Ana.",
    });
  });

  it("always has words, also for a reason it doesn't know", () => {
    expect(stopWords("secret_found: In .env.")).toMatchObject({
      title: "A secret is in the change",
      detail: "In .env.",
    });
    expect(stopWords("something_new")).toMatchObject({
      title: "This workspace stopped",
      detail: "",
    });
  });

  it("says why a turn didn't run, and nothing for one that went well", () => {
    expect(turnNote({ state: "done", reason: "" }, "Ana")).toBe("");
    expect(turnNote({ state: "running", reason: "" }, "Ana")).toBe("");
    expect(turnNote({ state: "skipped", reason: "offline" }, "Ana")).toBe(
      "Skipped. Ana's computer was offline.",
    );
    expect(
      turnNote({ state: "failed", reason: "push_failed: The branch is protected" }, "Ana"),
    ).toBe("Didn't finish. The branch is protected.");
    expect(turnNote({ state: "failed", reason: "brand_new" }, "Ana")).toBe("Didn't finish.");
  });
});

describe("turns", () => {
  it("keeps the newest version of each, in the order they were sent", () => {
    const first = turn("a", { change: 5, state: "done" });
    const second = turn("b", { created_at: "2026-12-01T10:01:00Z" });
    const merged = mergeTurns(
      [second, first],
      [turn("a", { change: 2, state: "running" }), { ...second, change: 3, state: "running" }],
    );
    expect(merged.map(({ id, state }) => [id, state])).toEqual([
      ["a", "done"],
      ["b", "running"],
    ]);
  });

  it("goes by when a turn ran, and by when it was sent until then", () => {
    const at = "2026-12-01T11:00:00Z";
    expect(turnTime(turn("a", { started_at: at }))).toBe(Date.parse(at));
    expect(turnTime(turn("a"))).toBe(Date.parse("2026-12-01T10:00:00Z"));
  });

  it("moves only what waits, and never past the running turn", () => {
    const queue = [turn("r", { state: "running" }), turn("a"), turn("b"), turn("c")];
    expect(orderAfterMove(queue, "c", "a", false)).toEqual(["c", "a", "b"]);
    expect(orderAfterMove(queue, "a", "b", true)).toEqual(["b", "a", "c"]);
    expect(orderAfterMove(queue, "b", "r", true)).toEqual(["b", "a", "c"]);
    expect(orderAfterMove(queue, "r", "c", true)).toEqual(["a", "b", "c"]);
    expect(orderAfterMove(queue, "a", "a", true)).toEqual(["a", "b", "c"]);
  });
});

describe("joining", () => {
  const me = {
    user_id: "ana",
    device_id: "mac",
    device_name: "MacBook",
    project_ready: true,
    setup_version: 1,
    agent_ready: true,
    ready: false,
    online: true,
  };

  it("asks for the setup steps again when they changed", () => {
    expect(joiningSteps(workspace({ members: [me] }), "ana")).toEqual({
      computer: true,
      project: true,
      setup: false,
      agent: true,
      ready: false,
    });
    expect(joiningSteps(workspace({ setup_version: 1, members: [me] }), "ana").setup).toBe(true);
  });

  it("has everything left for someone who hasn't joined", () => {
    expect(Object.values(joiningSteps(workspace({ setup_version: 0 }), "ben"))).not.toContain(true);
  });
});

describe("setup steps", () => {
  it("reads one program with its arguments, and keeps quotes together", () => {
    expect(readStep("npm ci")).toEqual({ argv: ["npm", "ci"] });
    expect(readStep(`npm run "build all" --name='a b'`)).toEqual({
      argv: ["npm", "run", "build all", "--name=a b"],
    });
  });

  it("refuses what only a shell could run", () => {
    expect(readStep("npm ci && npm test")).toBeNull();
    expect(readStep("cat a | sort")).toBeNull();
    expect(readStep(`echo "open`)).toBeNull();
    expect(readSteps("npm ci\n\ncat a > b\nmake")).toEqual({
      steps: [{ argv: ["npm", "ci"] }],
      wrong: "cat a > b",
    });
  });

  it("writes them so they read back the same", () => {
    const steps = [{ argv: ["npm", "run", "build all"] }, { argv: ["echo", 'say "hi"', ""] }];
    expect(writeStep(steps[0]!)).toBe('npm run "build all"');
    expect(readSteps(writeSteps(steps))).toEqual({ steps });
  });
});
