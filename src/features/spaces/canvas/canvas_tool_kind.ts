import type * as Y from "yjs";
import type { JsonToolKind } from "@/features/spaces/rooms/json_room_tools";
import type { ShapeType } from "@canvas-engine/board/model";
import { canvasCodec } from "./canvas_codec";

export const FIELD = "content";
export const SHAPE_TYPES: ShapeType[] = [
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

export const canvasToolKind: JsonToolKind = {
  kind: "canvas",
  appId: "canvas",
  description:
    "Canvases in this Space: block pages with whiteboards, diagrams and tables, edited by people and agents together.",
  category: "canvas",
  codec: canvasCodec,
  scope: (doc) =>
    [
      doc.getXmlFragment(FIELD),
      doc.getMap("boards"),
      doc.getMap("meta"),
    ] as Y.AbstractType<unknown>[],
};
