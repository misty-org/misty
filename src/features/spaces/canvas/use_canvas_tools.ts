import { useEffect } from "react";
import type { LocalToolHandler } from "@/features/agents";
import { documentProperty, serveJsonRoomTools } from "@/features/spaces/rooms/json_room_tools";
import { SHAPE_TYPES, canvasToolKind } from "./canvas_tool_kind";

const loadCanvasTools = () => import("./canvas_tools");

const shapeSchema = {
  type: "object",
  properties: {
    type: { type: "string", enum: SHAPE_TYPES },
    x: { type: "number" },
    y: { type: "number" },
    w: { type: "number" },
    h: { type: "number" },
    text: { type: "string" },
    fill: { type: "string" },
    start: {
      type: "object",
      description:
        "An arrow's tail: { shapeId, anchor } with anchor top, right, bottom, left or center.",
    },
    end: { type: "object", description: "An arrow's head: { shapeId, anchor }." },
    route: { type: "string", enum: ["straight", "elbow"] },
  },
  required: ["type"],
};

const definitions = [
  {
    name: "canvas_read",
    description:
      "Read a canvas: its page as Markdown, and each whiteboard with its shapes (id, type, position, size, text, and for arrows what they connect).",
    inputSchema: {
      type: "object",
      properties: { canvas: documentProperty },
      required: ["canvas"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: true },
  },
  {
    name: "canvas_add",
    description:
      "Add to a canvas, live for everyone with it open: Markdown typed at the end of its page under your own cursor, and/or shapes on one of its whiteboards (sticky notes, rectangles, ellipses, diamonds, text, and arrows that bind to shapes by id).",
    inputSchema: {
      type: "object",
      properties: {
        canvas: documentProperty,
        markdown: { type: "string" },
        board: {
          type: "string",
          description: "The board's id from canvas_read; the first board when left out.",
        },
        shapes: { type: "array", items: shapeSchema },
      },
      required: ["canvas"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
  {
    name: "canvas_change",
    description:
      "Change a canvas: replace a passage of its page (quote `find` exactly; `replace` is Markdown), and/or change shapes on a whiteboard by id (position, size, text, fill, arrow ends).",
    inputSchema: {
      type: "object",
      properties: {
        canvas: documentProperty,
        find: { type: "string" },
        replace: { type: "string" },
        all: { type: "boolean" },
        board: { type: "string" },
        shapes: {
          type: "array",
          items: { type: "object", properties: { id: { type: "string" } }, required: ["id"] },
        },
      },
      required: ["canvas"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
  {
    name: "canvas_remove",
    description:
      "Remove shapes from a whiteboard by id, or a passage from the page (quote `find` exactly).",
    inputSchema: {
      type: "object",
      properties: {
        canvas: documentProperty,
        board: { type: "string" },
        ids: { type: "array", items: { type: "string" } },
        find: { type: "string" },
      },
      required: ["canvas"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false, destructiveHint: true },
  },
  {
    name: "canvas_undo",
    description: "Take back your own last change to a canvas, leaving everyone else's alone.",
    inputSchema: {
      type: "object",
      properties: { canvas: documentProperty },
      required: ["canvas"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
];

export function useCanvasTools(spaceId: string | undefined) {
  useEffect(() => {
    if (!spaceId) return;
    const handlers: Record<string, LocalToolHandler> = Object.fromEntries(
      definitions.map(({ name }) => [
        name,
        async (request: Parameters<LocalToolHandler>[0]) =>
          (await loadCanvasTools()).canvasToolHandlers(spaceId)[name](request),
      ]),
    );
    return serveJsonRoomTools(spaceId, canvasToolKind, definitions, handlers);
  }, [spaceId]);
}

export async function runCanvasAction(
  spaceId: string,
  runId: string,
  action: string,
  input: Record<string, unknown>,
) {
  return (await loadCanvasTools()).runCanvasAction(spaceId, runId, action, input);
}
