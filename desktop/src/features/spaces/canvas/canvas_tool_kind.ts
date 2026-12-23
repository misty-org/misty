import type * as Y from "yjs";
import type { JsonToolKind } from "@/features/spaces/rooms/json_room_tools";
import { canvasCodec } from "./canvas_codec";

export const FIELD = "content";
export const canvasToolKind: JsonToolKind = {
  kind: "canvas",
  appId: "canvas",
  codec: canvasCodec,
  scope: (doc) =>
    [
      doc.getXmlFragment(FIELD),
      doc.getMap("boards"),
      doc.getMap("meta"),
    ] as Y.AbstractType<unknown>[],
};
