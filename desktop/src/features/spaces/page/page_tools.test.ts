import { beforeEach, expect, it, vi } from "vitest";
import * as Y from "yjs";
import { Awareness } from "y-protocols/awareness";
import { joinAsAgent } from "@misty/runtime";
import { newPage } from "@misty/ui/page/engine";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  create: vi.fn(),
  place: vi.fn(),
  open: vi.fn(),
}));
vi.mock("@/features/spaces/api/artifacts", () => ({ artifactsAPI: mocks }));
vi.mock("@/features/spaces/artifacts/artifact_events", () => ({ announceArtifact: vi.fn() }));
vi.mock("@/features/spaces/rooms/json_room_tools", async (original) => ({
  ...(await original<object>()),
  openJsonSession: mocks.open,
  inJsonSession: (_session: unknown, work: () => unknown) => work(),
}));

import { loadPage, pageCodec } from "./page_codec";
import { pageToolKind } from "./page_tool_kind";
import { runNotebookAction } from "./page_tools";

const item = (id: string, more: Partial<Artifact> = {}) =>
  ({
    id,
    space_id: "sp",
    name: `${id}.page`,
    mime: pageCodec.mime,
    created_by: "me",
    ...more,
  }) as Artifact;
const said = async (action: string, input: Record<string, unknown>) => {
  const answer = await runNotebookAction("sp", "run_1", action, input);
  return (answer.content[0] as { text: string }).text;
};

function opened(doc: Y.Doc) {
  const agent = joinAsAgent(
    { doc, awareness: new Awareness(doc) },
    { id: "ag", name: "Scout" },
    { scope: pageToolKind.scope },
  );
  mocks.open.mockResolvedValue({ agent, artifact: item("plan"), spaceId: "sp" });
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.create.mockImplementation((_space, name, _blob, { place }) =>
    Promise.resolve(item("new", { name, open: false, ...place })),
  );
});

it("makes a page private to its owner, without saying its title twice", async () => {
  mocks.list.mockResolvedValue([]);
  const answer = JSON.parse(await said("create", { title: "Notes", markdown: "# Notes\n\nHello" }));
  expect(answer).toMatchObject({ title: "Notes", kind: "page", whoSeesIt: "only your owner" });
  const [, name, blob, options] = mocks.create.mock.calls[0]!;
  expect(name).toBe("Notes.page");
  expect(options.place).toEqual({ shared: false });
  const doc = new Y.Doc();
  loadPage(doc, await (blob as Blob).text());
  expect(doc.getMap("meta").get("title")).toBe("Notes");
  expect(doc.getXmlFragment("page").toString()).toContain("Hello");
  expect(doc.getXmlFragment("page").toString()).not.toContain("Notes");
});

it("puts a page in a notebook, and refuses one that isn't there", async () => {
  mocks.list.mockResolvedValue([item("book", { name: "Launch.notebook", notebook: true })]);
  await said("create", { title: "Plan", notebookId: "book" });
  expect(mocks.create.mock.calls[0]![3].place).toEqual({ notebook_id: "book" });
  await expect(said("create", { title: "Plan", notebookId: "gone" })).rejects.toThrow(
    "no notebook",
  );
  await expect(
    said("create", { title: "Plan", kind: "notebook", notebookId: "book" }),
  ).rejects.toThrow("another notebook");
});

it("reads a page as Markdown, with the pages of a notebook its owner can see", async () => {
  mocks.list.mockResolvedValue([
    item("plan", { name: "Launch.notebook", notebook: true, open: true }),
    item("tasks", { notebook_id: "plan" }),
  ]);
  const doc = newPage("Launch", [
    {
      type: "row",
      content: [
        {
          type: "line",
          attrs: { kind: "heading", level: 2 },
          content: [{ type: "text", text: "Goals" }],
        },
      ],
    },
    {
      type: "row",
      content: [
        {
          type: "line",
          attrs: { kind: "todo", checked: true },
          content: [{ type: "text", text: "Ship" }],
        },
      ],
    },
  ]);
  opened(doc);
  const read = JSON.parse(await said("read", { artifactId: "plan" }));
  expect(read.title).toBe("Launch");
  expect(read.markdown).toContain("## Goals");
  expect(read.markdown).toMatch(/- \[x\] Ship/);
  expect(read.pages).toEqual([
    expect.objectContaining({ id: "tasks", whoSeesIt: "only your owner" }),
  ]);
});

it("writes at the end of an open page, block by block", async () => {
  const doc = newPage("Plan", []);
  opened(doc);
  await said("write", {
    artifactId: "plan",
    markdown: "## Next\n\nFirst **step**\n\n- one\n  - two\n\n| a | b |\n|---|---|\n| 1 | 2 |",
  });
  const read = JSON.parse(
    await (mocks.list.mockResolvedValue([item("plan")]), said("read", { artifactId: "plan" })),
  );
  expect(read.markdown).toMatch(/^## Next\n\nFirst \*\*step\*\*/);
  expect(read.markdown).toMatch(/- one\n\s+- two/);
  expect(read.markdown).toMatch(/\| 1\s+\| 2\s+\|/);
});

it("replaces a passage and leaves the rest of the page alone", async () => {
  const doc = newPage("Plan", [
    {
      type: "row",
      content: [{ type: "line", content: [{ type: "text", text: "Send it on Tuesday." }] }],
    },
    {
      type: "row",
      content: [
        { type: "line", attrs: { kind: "bullet" }, content: [{ type: "text", text: "Keep" }] },
      ],
    },
  ]);
  opened(doc);
  mocks.list.mockResolvedValue([item("plan")]);
  await said("write", { artifactId: "plan", find: "Tuesday", markdown: "Friday" });
  expect(JSON.parse(await said("read", { artifactId: "plan" })).markdown).toBe(
    "Send it on Friday.\n\n- Keep",
  );
  await said("write", {
    artifactId: "plan",
    find: "Send it on Friday.",
    markdown: "# Done\n\nSent.",
  });
  expect(JSON.parse(await said("read", { artifactId: "plan" })).markdown).toBe(
    "# Done\n\nSent.\n\n- Keep",
  );
  await said("write", { artifactId: "plan", mode: "replace", markdown: "Only this" });
  expect(JSON.parse(await said("read", { artifactId: "plan" })).markdown).toBe("Only this");
});

it("moves a page without ever saying who may see it", async () => {
  mocks.list.mockResolvedValue([
    item("plan"),
    item("book", { name: "Launch.notebook", notebook: true, open: true }),
  ]);
  mocks.place.mockResolvedValue(item("plan", { notebook_id: "book" }));
  await said("move", { artifactId: "plan", notebookId: "book" });
  expect(mocks.place).toHaveBeenCalledWith("sp", "plan", { notebook_id: "book" });
});
