import { describe, expect, it } from "vitest";
import { brainOf, canShare, factsAbout, isRefreshing, learnedFrom, whoSees } from "./memory_brain";
import type { MemoryFact, MemoryGraphData, MemoryRefresh } from "./memory_types";

const refresh: MemoryRefresh = {
  every_minutes: 60,
  device_id: "",
  engine_id: "",
  model: "",
  token_limit: 20_000,
  last_state: "",
  last_learned: 0,
  last_tokens: 0,
};
const acme = { key: "project:acme", kind: "project" as const, name: "Acme" };
const event = {
  id: "e1",
  kind: "chat" as const,
  source_id: "s1",
  title: "Moved the launch",
  line: "",
  state: "done",
  happened_at: "2026-12-12T10:00:00Z",
};
const data: MemoryGraphData = {
  space_id: "harbor",
  facts: [
    {
      id: "f2",
      statement: "Acme launches on 12 January",
      owner_name: "ana",
      mine: true,
      shared: true,
      learned_at: "2026-12-12T10:00:00Z",
      subjects: [acme],
      chats: ["s1"],
    },
    {
      id: "f1",
      statement: "Acme launches on 5 January",
      owner_name: "ana",
      mine: true,
      shared: true,
      learned_at: "2026-11-01T10:00:00Z",
      until: "2026-12-12T10:00:00Z",
      subjects: [acme],
      chats: [],
    },
  ],
  events: [event],
  how_tos: [],
  now: [
    {
      session_id: "s2",
      title: "Fix the prices",
      state: "running",
      since: "2026-12-26T10:00:00Z",
      uses: ["f2", "gone"],
    },
  ],
  offers: [],
  refresh,
};
const fact: MemoryFact = {
  ...data.facts[0]!,
  owner_user_id: "u",
  space_id: "harbor",
  origin: "agent",
  revision: 1,
  uses: 0,
  sources: [
    { kind: "channel", place_id: "c", label: "#launch", happened_at: "2026-12-12T10:00:00Z" },
  ],
  before: [],
};

describe("the brain", () => {
  it("joins each memory to what it is about, came from and is used for", () => {
    const { nodes, links } = brainOf(data);
    expect(nodes.find((node) => node.id === "about:project:acme")).toMatchObject({
      subject: true,
      at: Date.parse("2026-11-01T10:00:00Z"),
    });
    expect(links).toContainEqual({ from: "e1", to: "f2", kind: "source" });
    expect(links.filter((link) => link.kind === "use")).toEqual([
      { from: "now:s2", to: "f2", kind: "use" },
    ]);
    expect(factsAbout(data, acme.key).map((item) => item.id)).toEqual(["f2"]);
    expect(learnedFrom(data, event).map((item) => item.id)).toEqual(["f2"]);
  });

  it("says who can see a fact and why", () => {
    expect(whoSees(fact, "Harbor")).toBe("Everyone in Harbor, because they can open #launch");
    const closed = { ...fact, shared: false };
    expect(whoSees(closed, "Harbor")).toBe("Only you, because you made it private");
    expect(canShare(closed)).toBe(true);
    const own = { ...closed, sources: [{ ...fact.sources[0]!, kind: "chat" as const }] };
    expect(canShare(own)).toBe(false);
  });

  it("is refreshing until the computer has answered", () => {
    const asked = { ...refresh, asked_at: "2026-12-26T10:00:00Z" };
    expect(isRefreshing(asked)).toBe(true);
    expect(isRefreshing({ ...asked, last_at: "2026-12-26T10:01:00Z" })).toBe(false);
  });
});
