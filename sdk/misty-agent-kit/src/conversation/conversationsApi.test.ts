import { describe, expect, it, vi } from "vitest";
import {
  changeConversation,
  deleteConversation,
  listTurns,
  putTurns,
  saveConversation,
  turnsSince,
} from "./conversationsApi";
import type { ServerRequest } from "@misty/core/request";

const row = {
  id: "c1",
  workspace_id: "w1",
  thread_id: "t1",
  device_id: "mac",
  engine_id: "claude",
  title: "Renamed on the phone",
  status: "idle",
  revision: 7,
  created_at: "",
  updated_at: "",
};
const refused = (status: number) => Object.assign(new Error("refused"), { status });
const document = (id: string) => ({
  run: { id, owner_user_id: "me", session_id: "c1", prompt: "hi" },
  events: [],
  status: "completed",
});

function server(answer: (method: string, path: string, body: unknown) => unknown) {
  const request = vi.fn(async (path: string, init?: { method?: string; body?: string }) =>
    answer(init?.method ?? "GET", path, init?.body ? JSON.parse(init.body) : undefined),
  );
  return request as unknown as ServerRequest & typeof request;
}

describe("conversations on the server", () => {
  it("changes only the fields given, and tries again when another device was first", async () => {
    let tries = 0;
    const request = server((method, _path, body) => {
      if (method === "GET") return { sessions: [{ ...row, revision: 7 + tries }] };
      if (tries++ === 0) throw refused(409);
      return body;
    });
    expect(await changeConversation(request, "c1", { archived: true })).toMatchObject({
      title: row.title,
      device_id: "mac",
      archived: true,
      expected_revision: 8,
    });
    expect(await changeConversation(request, "gone", { title: "x" })).toBeNull();
  });

  it("keeps a title changed on another device when the computer saves", async () => {
    const request = server((method, _path, body) => {
      if (method === "GET") return { sessions: [row] };
      if ((body as { expected_revision: number }).expected_revision !== 7) throw refused(409);
      return body;
    });
    const change = { workspace_id: "w1", title: "Old title", status: "working" };
    expect(await saveConversation(request, "c1", change, 3)).toMatchObject({
      title: row.title,
      status: "working",
    });
  });

  it("knows a deleted conversation from one that is new", async () => {
    const request = server(() => {
      throw refused(404);
    });
    expect(await saveConversation(request, "c1", {}, 3)).toBeNull();
    await expect(saveConversation(request, "c1", {}, 0)).rejects.toThrow("refused");
    await expect(deleteConversation(request, "c1")).resolves.toBeUndefined();
  });

  it("reads pages, skips what it can't read and catches up in steps", async () => {
    const request = server((_method, path) => {
      if (path.endsWith("?after=5"))
        return { turns: [{ change: 6, document: document("r1") }], has_more: true };
      if (path.endsWith("?after=6")) return { turns: [{ change: 9, document: document("r2") }] };
      return {
        turns: [
          { change: 4, document: {} },
          { change: 5, document: document("r0") },
        ],
      };
    });
    const first = await listTurns(request, "workspace:w1:pty");
    expect(request.mock.calls[0]![0]).toBe("/me/agent-sessions/workspace%3Aw1%3Apty/turns");
    expect([first.turns.length, first.change, first.hasMore]).toEqual([1, 5, false]);
    const next = await turnsSince(request, "c1", first.change);
    expect(next.turns.map((turn) => turn.run.id)).toEqual(["r1", "r2"]);
    expect(next.change).toBe(9);
  });

  it("sends each turn's document as it was saved", async () => {
    const request = server((_method, _path, body) => body);
    const turn = { id: "r1", state: "completed", startedAt: 0, document: '{"a":"\\"b\\""}' };
    expect(await putTurns(request, "c1", [turn, { ...turn, id: "r2" }])).toEqual({
      turns: ["r1", "r2"].map((id) => ({
        id,
        state: "completed",
        started_at: "1970-01-01T00:00:00.000Z",
        document: { a: '"b"' },
      })),
    });
  });
});
