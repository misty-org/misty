import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  replies: {} as Record<string, unknown>,
  asked: [] as string[],
}));

vi.mock("@/api/client", () => ({
  apiRequest: vi.fn(async (path: string) => {
    host.asked.push(path);
    const reply = host.replies[path];
    if (reply instanceof Error) throw reply;
    return reply;
  }),
}));
vi.mock("@/features/agents/local_run", () => ({
  spacePath: (spaceId: string, path: string) => `/spaces/${spaceId}${path}`,
}));

import { resolveContext } from "./resolved_context";

const ref = (patch: Record<string, unknown>) =>
  ({ kind: "note", id: "n1", title: "", spaceId: "s1", ...patch }) as never;

beforeEach(() => {
  host.replies = {};
  host.asked = [];
});

describe("resolveContext", () => {
  it("reads nothing while signed out", async () => {
    expect(await resolveContext([ref({})], false)).toEqual([]);
    expect(host.asked).toEqual([]);
  });

  it("reads a note with a short excerpt as its citation", async () => {
    host.replies["/spaces/s1/notes/n1"] = {
      id: "n1",
      title: "",
      markdown: `  ${"word ".repeat(80)}  `,
      revision: 3,
    };
    const [source] = await resolveContext([ref({ title: "Plan" }), ref({ title: "Plan" })], true);
    expect(host.asked).toEqual(["/spaces/s1/notes/n1"]);
    expect(source).toMatchObject({
      kind: "note",
      title: "Plan",
      citation: { id: "n1", kind: "note", href: "", revision: 3 },
    });
    expect([...source!.citation.excerpt!]).toHaveLength(240);
    expect(source!.citation.excerpt!.endsWith("…")).toBe(true);
  });

  it("reads a Space's chat as lines of who said what", async () => {
    host.replies["/spaces/s1/messages?limit=100"] = {
      messages: [
        {
          created_at: "2026-01-01",
          sender_name: "Ana",
          content: [
            { type: "text", text: "Hi " },
            { type: "mention", label: "Sam" },
          ],
        },
        { created_at: "2026-01-02", sender_name: "Sam", content: [{ type: "image" }] },
      ],
    };
    host.replies["/spaces/s1/conversations/dm%201/messages?limit=100"] = { messages: [] };
    const sources = await resolveContext(
      [
        ref({ kind: "space.chat", id: "everyone" }),
        ref({ kind: "Space.Chat", id: "dm 1", title: "Sam" }),
      ],
      true,
    );
    expect(sources[0]).toMatchObject({
      kind: "space.chat",
      title: "Space chat",
      content: "2026-01-01 — Ana: Hi @Sam",
      citation: { href: "/spaces/s1/chat" },
    });
    expect(sources[1]!.citation.href).toBe("/spaces/s1/chat?conversation=dm%201");
  });

  it("keeps the part of a long chat around what it is about", async () => {
    const filler = Array.from({ length: 400 }, (_, i) => ({
      created_at: "t",
      sender_name: "A",
      content: [{ type: "text", text: `line ${i} ${"x".repeat(20)}` }],
    }));
    filler.splice(100, 0, {
      created_at: "t",
      sender_name: "B",
      content: [{ type: "text", text: "the launch date" }],
    });
    host.replies["/spaces/s1/conversations/c/messages?limit=100"] = { messages: filler };
    const [source] = await resolveContext(
      [ref({ kind: "space.chat", id: "c", title: "launch date" })],
      true,
    );
    expect(source!.content.length).toBe(8_000);
    expect(source!.content).toContain("the launch date");
    expect(source!.content).not.toContain("line 0 ");
  });

  it("passes a workspace scope through without loading it", async () => {
    const [source] = await resolveContext(
      [ref({ kind: "workspace.scope", id: "w", title: "Files", metadata: { members: '["a"]' } })],
      true,
    );
    expect(source!.content).toMatch(/Contents have not been loaded: \["a"\]$/);
    expect(
      await resolveContext(
        [
          ref({ kind: "workspace.scope", id: "x", metadata: { members: "{bad" } }),
          ref({ kind: "workspace.scope", id: "y", metadata: {} }),
        ],
        true,
      ),
    ).toEqual([]);
  });

  it("skips kinds it doesn't know, references with no Space and ones that fail", async () => {
    host.replies["/spaces/s1/notes/gone"] = new Error("404");
    expect(
      await resolveContext(
        [
          ref({ kind: "file" }),
          ref({ spaceId: " " }),
          ref({ kind: "space.chat", spaceId: "" }),
          ref({ id: "gone" }),
        ],
        true,
      ),
    ).toEqual([]);
  });
});
