import { beforeEach, expect, it, vi } from "vitest";

const rows = new Map<string, string>();
const key = (kind: string, id: string) => `${kind}:${id}`;
vi.mock("@/features/agents/conversations/state/local_chats", () => ({
  localDocuments: {
    list: async (_account: string, kind: string) =>
      [...rows].filter(([at]) => at.startsWith(`${kind}:`)).map(([, row]) => row),
    get: async (_account: string, kind: string, id: string) => rows.get(key(kind, id)) ?? null,
    swap: async (
      _account: string,
      kind: string,
      id: string,
      expected: string | null,
      next: string,
    ) => {
      if ((rows.get(key(kind, id)) ?? null) !== expected) return false;
      rows.set(key(kind, id), next);
      return true;
    },
    remove: async (_account: string, kind: string, id: string) => void rows.delete(key(kind, id)),
  },
}));
vi.mock("./agent_account", () => ({ agentAccountId: () => "acct", isSignedIn: () => false }));
vi.mock("@/features/app-windows", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  spaceForNewItems: () => "space_one",
}));
const notes = new Map<string, { revision: number; state: unknown }>();
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: async (
    command: string,
    input: { scope: string; revision?: number; document?: unknown },
  ) => {
    const note = notes.get(input.scope) ?? { revision: 0, state: null };
    notes.set(input.scope, note);
    if (command === "settings_session_commit") {
      if (input.revision !== note.revision) throw new Error("SETTINGS_REVISION_CONFLICT");
      note.revision += 1;
      note.state = input.document ?? null;
    }
    return { revision: note.revision, state: note.state };
  },
}));

import { listPersonalAgents } from "./personal_agents_api";

beforeEach(() => {
  rows.clear();
  notes.clear();
});

const handMade = (id: string, created_at: string) => ({
  id,
  owner_user_id: "acct",
  name: "Codex",
  instructions: "",
  engine: "codex",
  enabled: true,
  system_managed: false,
  version: 1,
  created_at,
  updated_at: created_at,
});

it("merges the copy made when the engine was found into the person's own agent", async () => {
  const own = handMade("personal_own", "2026-01-01T00:00:00.000Z");
  const copy = handMade("personal_engine_codex", "2026-02-01T00:00:00.000Z");
  rows.set(key("agent", own.id), JSON.stringify(own));
  rows.set(key("agent", copy.id), JSON.stringify(copy));
  rows.set(key("conversation", "c1"), JSON.stringify({ id: "c1", agentId: copy.id }));
  const agents = await listPersonalAgents("acct");
  expect(agents.filter((agent) => agent.engine === "codex").map((agent) => agent.id)).toEqual([
    own.id,
  ]);
  expect(JSON.parse(rows.get(key("conversation", "c1"))!)).toMatchObject({ agentId: own.id });
});

it("keeps every agent the person made, even two alike on one engine", async () => {
  for (const agent of [
    handMade("personal_a", "2026-01-01T00:00:00.000Z"),
    handMade("personal_b", "2026-02-01T00:00:00.000Z"),
  ])
    rows.set(key("agent", agent.id), JSON.stringify(agent));
  expect(
    (await listPersonalAgents("acct")).filter((agent) => agent.engine === "codex"),
  ).toHaveLength(2);
});

it("keeps Misty's own agent from before, hidden from new work, so its old chats keep it", async () => {
  const misty = { ...handMade("personal_misty", "2025-01-01T00:00:00.000Z"), name: "Misty" };
  rows.set(
    key("agent", misty.id),
    JSON.stringify({ ...misty, engine: undefined, system_managed: true }),
  );
  const agents = await listPersonalAgents("acct");
  expect(agents.find((agent) => agent.id === "personal_misty")).toMatchObject({
    system_managed: true,
  });
});

it("makes no agent by itself, only lists the ones the person made", async () => {
  expect(await listPersonalAgents("acct")).toEqual([]);
  rows.set(
    key("agent", "personal_own"),
    JSON.stringify(handMade("personal_own", "2026-01-01T00:00:00.000Z")),
  );
  expect((await listPersonalAgents("acct")).map((agent) => agent.id)).toEqual(["personal_own"]);
});

it("renames an agent still called after its engine once, then leaves its name to the person", async () => {
  const old = handMade("personal_engine_codex", "2026-01-01T00:00:00.000Z");
  rows.set(key("agent", old.id), JSON.stringify(old));
  const [renamed] = await listPersonalAgents("acct");
  expect(renamed).toMatchObject({ id: old.id, name: "Juno", engine: "codex", version: 2 });
  rows.set(key("agent", old.id), JSON.stringify({ ...renamed, name: "Codex", version: 3 }));
  expect((await listPersonalAgents("acct"))[0]?.name).toBe("Codex");
});
