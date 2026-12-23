import { Editor, generateJSON, getSchema } from "@tiptap/core";
import { Awareness } from "y-protocols/awareness";
import * as Y from "yjs";
import {
  typeIntoRichText,
  type RichTextKit,
  type RichTextTypist,
} from "@misty/runtime/text/tiptap";
import {
  addShape,
  boardsRoot,
  canvasExtensions,
  deleteShape,
  getBoardMap,
  readShapes,
  updateShape,
  type Shape,
  type ShapeType,
} from "@misty/ui/canvas/engine";
import { LocalToolRejected } from "@/features/agents";
import { useAgentPaceStore } from "@/features/spaces/rooms/agent_pace";
import {
  asText,
  inJsonSession,
  openJsonSession,
  toolText,
  type JsonRoomSession,
} from "@/features/spaces/rooms/json_room_tools";
import { personColor } from "@/shared/lib/person_tone";
import { canvasMarkdown } from "./canvas_export";
import { FIELD, canvasToolKind as kind } from "./canvas_tool_kind";

const SHAPE_TYPES: ShapeType[] = [
  "sticky",
  "rect",
  "ellipse",
  "diamond",
  "text",
  "arrow",
  "pen",
  "swatch",
  "image",
];

const nobody = { id: "agent", name: "Agent", color: personColor("agent") };

function extensionsFor(doc: Y.Doc) {
  return canvasExtensions({ doc, awareness: new Awareness(doc), role: "view", me: nobody });
}

const schemaDoc = new Y.Doc();
let kit: RichTextKit | null = null;

function markdownOf(doc: Y.Doc): string {
  const copy = new Y.Doc();
  Y.applyUpdate(copy, Y.encodeStateAsUpdate(doc));
  const editor = new Editor({ extensions: extensionsFor(copy), editable: false });
  try {
    return canvasMarkdown(editor, "");
  } finally {
    editor.destroy();
    copy.destroy();
  }
}

function canvasKit(): RichTextKit {
  if (kit) return kit;
  const extensions = extensionsFor(schemaDoc);
  const schema = getSchema(extensions);
  kit = {
    schema,
    parse: () => {
      throw new Error("Use parseMarkdown.");
    },
    serialize: (json) => {
      const copy = new Y.Doc();
      const editor = new Editor({ extensions: extensionsFor(copy), editable: false });
      try {
        editor.commands.setContent(json, { emitUpdate: false });
        return canvasMarkdown(editor, "");
      } finally {
        editor.destroy();
        copy.destroy();
      }
    },
  };
  return kit;
}

async function markdownKit(markdown: string): Promise<RichTextKit> {
  const base = canvasKit();
  const { marked } = await import("marked");
  const html = marked.parse(markdown, { async: false });
  const json = generateJSON(html, extensionsFor(schemaDoc));
  return { ...base, parse: () => json };
}

function boardIds(doc: Y.Doc): string[] {
  return [...boardsRoot(doc).keys()];
}

function boardOf(doc: Y.Doc, input: Record<string, unknown>): string {
  const ids = boardIds(doc);
  const asked = typeof input.board === "string" ? input.board : ids[0];
  if (!asked || !getBoardMap(doc, asked))
    throw new LocalToolRejected(
      "not_found",
      ids.length
        ? `There's no board ${String(input.board)}. Its boards are ${ids.join(", ")}.`
        : "This canvas has no whiteboard yet.",
    );
  return asked;
}

function shapeInput(value: unknown): Omit<Shape, "id"> {
  if (typeof value !== "object" || value === null)
    throw new LocalToolRejected("invalid_request", "Each shape has to be an object.");
  const shape = value as Record<string, unknown>;
  if (!SHAPE_TYPES.includes(shape.type as ShapeType))
    throw new LocalToolRejected(
      "invalid_request",
      `A shape's type is one of ${SHAPE_TYPES.join(", ")}.`,
    );
  return shape as unknown as Omit<Shape, "id">;
}

const typists = new WeakMap<JsonRoomSession, RichTextTypist>();

function typistFor(session: JsonRoomSession, using: RichTextKit): RichTextTypist {
  const agent = session.agent.agent;
  const made = typeIntoRichText(session.agent, {
    field: FIELD,
    kit: using,
    user: { name: agent.name, color: personColor(agent.id) },
  });
  typists.set(session, made);
  return made;
}

export async function runCanvasAction(
  spaceId: string,
  runId: string,
  action: string,
  input: Record<string, unknown>,
) {
  const session = await openJsonSession(spaceId, asText(input, "canvas"), runId, kind);
  return inJsonSession(session, async () => {
    const doc = session.agent.doc;
    if (action === "read") {
      const boards = boardIds(doc).map((id) => ({ id, shapes: readShapes(getBoardMap(doc, id)!) }));
      return toolText(
        JSON.stringify({
          title: String(doc.getMap("meta").get("title") ?? ""),
          page: markdownOf(doc),
          boards,
        }),
      );
    }
    if (action === "board_read") {
      const board = boardOf(doc, input);
      return toolText(JSON.stringify({ board, shapes: readShapes(getBoardMap(doc, board)!) }));
    }
    const pace = useAgentPaceStore.getState();
    const agentId = runId || "agent";
    const agentName = session.agent.agent.name;
    pace.beginWork(session.artifact.id, {
      agentId,
      name: String(agentName),
      detail: action === "write" ? "Typing in canvas" : `Editing canvas (${action})`,
      target: { kind: "canvas" },
    });
    try {
      if (action === "write") {
        const markdown = asText(input, "markdown");
        const kitInstance = await markdownKit(markdown);
        if (typeof input.find === "string" && input.find) {
          const count = await typistFor(session, kitInstance).replace(input.find, markdown, {
            all: input.all === true,
          });
          return toolText(`Replaced ${count} passage${count === 1 ? "" : "s"}.`);
        }
        if (input.mode === "replace") {
          const existing = markdownOf(doc).trim();
          if (existing)
            await typistFor(session, kitInstance).replace(existing, markdown, { all: false });
          else await typistFor(session, kitInstance).append(markdown);
        } else {
          await typistFor(session, kitInstance).append(markdown);
        }
        return toolText("Updated canvas page.");
      }
      if (action === "board_add") {
        if (!Array.isArray(input.shapes) || !input.shapes.length) {
          throw new LocalToolRejected("invalid_request", "Provide a non-empty shapes array.");
        }
        const board = boardOf(doc, input);
        const shapes = input.shapes.map(shapeInput);
        const made: string[] = [];
        session.agent.transact(() => {
          for (const shape of shapes) made.push(addShape(doc, board, shape));
        });
        return toolText(JSON.stringify({ board, added: made }));
      }
      if (action === "board_update") {
        const board = boardOf(doc, input);
        const id = asText(input, "id");
        const patch = (
          typeof input.patch === "object" && input.patch !== null ? input.patch : {}
        ) as Partial<Shape>;
        session.agent.transact(() => updateShape(doc, board, id, patch));
        return toolText(`Updated shape ${id}.`);
      }
      if (action === "board_remove") {
        const board = boardOf(doc, input);
        const ids = Array.isArray(input.ids)
          ? input.ids.filter((id): id is string => typeof id === "string")
          : [];
        session.agent.transact(() => {
          for (const id of ids) deleteShape(doc, board, id);
        });
        return toolText(`Removed ${ids.length} shape${ids.length === 1 ? "" : "s"}.`);
      }
      if (action === "undo") {
        return toolText(session.agent.undo() ? "Undone." : "Nothing to undo.");
      }
      if (action === "redo") {
        return toolText(session.agent.redo() ? "Redone." : "Nothing to redo.");
      }
      throw new LocalToolRejected("invalid_request", `Unknown canvas action: ${action}`);
    } finally {
      pace.endWork(session.artifact.id, agentId);
    }
  });
}
