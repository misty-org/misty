import { jsonResult, textResult } from "@misty/runtime";
import {
  RichTextEditRejected,
  typeIntoRichText,
  type RichTextKit,
} from "@misty/runtime/text/tiptap";
import {
  PAGE_FIELD,
  loadMarkdown,
  newPage,
  pageDocSchema,
  pageFromState,
  readMarkdown,
  rowsText,
  startPage,
} from "@misty/ui/page/engine";
import type * as Y from "yjs";
import { LocalToolRejected } from "@/features/agents";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import {
  artifactDisplayTitle,
  artifactTypeLabel,
} from "@/features/spaces/artifacts/artifact_kinds";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { fileNameFor } from "@/features/spaces/library/library_names";
import { useAgentPaceStore } from "@/features/spaces/rooms/agent_pace";
import { asText, inJsonSession, openJsonSession } from "@/features/spaces/rooms/json_room_tools";
import { roomKinds } from "@/features/spaces/rooms/room_kinds";
import { personColor } from "@/shared/lib/person_tone";
import { pageCodec, pageMeta, readPageFile, savePage } from "./page_codec";
import { pageMarkdown, withPageBlocks } from "./page_export";
import { pageToolKind } from "./page_tool_kind";

type ToolResult = ReturnType<typeof jsonResult>;

const rejected = (message: string) => new LocalToolRejected("invalid_request", message);
const optional = (input: Record<string, unknown>, key: string) =>
  typeof input[key] === "string" ? input[key].trim() : "";

const titlesOf = (items: Artifact[]) => ({
  file: (id: string) => {
    const item = items.find((other) => other.id === id);
    return item ? artifactDisplayTitle(item.name) : "Page";
  },
});

const markdownOf = (doc: Y.Doc, items: Artifact[]) =>
  withPageBlocks(doc, titlesOf(items), (editor) => pageMarkdown(editor, "").trimEnd());

const kit: RichTextKit = {
  get schema() {
    return pageDocSchema();
  },
  parse: (markdown) => {
    const rows = readMarkdown(markdown);
    return {
      type: "doc",
      content: rows.length ? rows : [{ type: "row", content: [{ type: "line" }] }],
    };
  },
  serialize: (json) => rowsText(json.content ?? [], { file: () => "Page" }),
};

/** Agents often start a page with its title as a heading; the page shows its title already. */
function withoutTitle(markdown: string, title: string): string {
  const [first = "", ...rest] = markdown.trimStart().split("\n");
  const heading = /^#\s+(.+?)\s*#*$/.exec(first)?.[1];
  return heading?.toLowerCase() === title.toLowerCase() ? rest.join("\n").trimStart() : markdown;
}

function notebookNamed(items: Artifact[], id: string): Artifact {
  const book = items.find((item) => item.id === id && item.notebook);
  if (!book) throw new LocalToolRejected("not_found", `There's no notebook ${id} in this Space.`);
  return book;
}

const shown = (item: Artifact) => ({
  id: item.id,
  title: artifactDisplayTitle(item.name),
  kind: item.notebook ? "notebook" : artifactTypeLabel(item).toLowerCase(),
  notebookId: item.notebook_id || undefined,
  whoSeesIt: item.open ? "everyone in the Space" : "only your owner",
});

async function create(spaceId: string, input: Record<string, unknown>): Promise<ToolResult> {
  const title = asText(input, "title").trim();
  if (!title) throw rejected("Give it a title.");
  const notebook = input.kind === "notebook";
  const into = optional(input, "notebookId");
  if (notebook && into) throw rejected("A notebook can't go into another notebook.");
  if (into) notebookNamed(await artifactsAPI.list(spaceId), into);
  await loadMarkdown();
  const markdown = withoutTitle(optional(input, "markdown"), title);
  const doc = newPage(title, markdown ? readMarkdown(markdown) : []);
  try {
    const made = await artifactsAPI.create(
      spaceId,
      fileNameFor(`Untitled.${notebook ? "notebook" : roomKinds.page.extension}`, title),
      new Blob([savePage(doc)], { type: pageCodec.mime }),
      {
        mime: pageCodec.mime,
        place: notebook ? { notebook: true } : into ? { notebook_id: into } : { shared: false },
      },
    );
    announceArtifact(made);
    return jsonResult(shown(made));
  } finally {
    doc.destroy();
  }
}

async function read(spaceId: string, runId: string, id: string): Promise<ToolResult> {
  const items = await artifactsAPI.list(spaceId);
  const item = items.find((other) => other.id === id);
  if (!item || !roomKinds.page.opens(item.name))
    throw new LocalToolRejected("not_found", `There's no page ${id} in this Space.`);
  const answer = (doc: Y.Doc) => {
    const title = String(pageMeta(doc).get("title") ?? "").trim();
    return jsonResult({
      ...shown(item),
      title: title || artifactDisplayTitle(item.name),
      markdown: markdownOf(doc, items),
      ...(item.notebook
        ? { pages: items.filter((other) => other.notebook_id === item.id).map(shown) }
        : {}),
    });
  };
  try {
    const session = await openJsonSession(spaceId, id, runId, pageToolKind);
    return await inJsonSession(session, () => answer(session.agent.doc));
  } catch (cause) {
    // Someone who may only look has no part in the open page; its last saved version is as good.
    if (!(cause instanceof LocalToolRejected) || cause.code !== "read_only") throw cause;
    const doc = pageFromState(readPageFile(await (await artifactsAPI.content(spaceId, id)).text()));
    try {
      return answer(doc);
    } finally {
      doc.destroy();
    }
  }
}

async function write(
  spaceId: string,
  runId: string,
  input: Record<string, unknown>,
): Promise<ToolResult> {
  const markdown = asText(input, "markdown");
  const find = optional(input, "find");
  await loadMarkdown();
  const session = await openJsonSession(spaceId, asText(input, "artifactId"), runId, pageToolKind);
  return inJsonSession(session, async () => {
    const { agent } = session.agent;
    const pace = useAgentPaceStore.getState();
    const worker = runId || "agent";
    startPage(session.agent.doc);
    pace.beginWork(session.artifact.id, {
      agentId: worker,
      name: String(agent.name),
      detail: "Writing",
      target: { kind: "page" },
    });
    try {
      const typist = typeIntoRichText(session.agent, {
        field: PAGE_FIELD,
        kit,
        user: { name: agent.name, color: personColor(agent.id) },
      });
      if (find) {
        const count = await typist.replace(find, markdown, { all: input.all === true });
        return textResult(`Replaced ${count} passage${count === 1 ? "" : "s"}.`);
      }
      const title = String(pageMeta(session.agent.doc).get("title") ?? "");
      const words = withoutTitle(markdown, title);
      if (input.mode === "replace") typist.write(words);
      else await typist.append(words);
      return textResult("The page is written.");
    } catch (cause) {
      if (cause instanceof RichTextEditRejected)
        throw new LocalToolRejected("invalid_request", cause.message);
      throw cause;
    } finally {
      pace.endWork(session.artifact.id, worker);
    }
  });
}

async function move(spaceId: string, input: Record<string, unknown>): Promise<ToolResult> {
  const id = asText(input, "artifactId").trim();
  const into = optional(input, "notebookId");
  const items = await artifactsAPI.list(spaceId);
  const item = items.find((other) => other.id === id);
  if (!item) throw new LocalToolRejected("not_found", `There's no page ${id} in this Space.`);
  if (item.notebook) throw rejected("A notebook can't go into another notebook.");
  if (into) notebookNamed(items, into);
  // The server keeps whatever was private that way, wherever it goes.
  const moved = await artifactsAPI.place(spaceId, id, { notebook_id: into });
  announceArtifact(moved);
  return jsonResult(shown(moved));
}

export async function runNotebookAction(
  spaceId: string,
  runId: string,
  action: string,
  input: Record<string, unknown>,
): Promise<ToolResult> {
  switch (action) {
    case "create":
      return create(spaceId, input);
    case "read":
      return read(spaceId, runId, asText(input, "artifactId").trim());
    case "write":
      return write(spaceId, runId, input);
    case "move":
      return move(spaceId, input);
    default:
      throw rejected(`Unknown notebook action: ${action}`);
  }
}
