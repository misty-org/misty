import type * as Y from "yjs";
import { pageFragment } from "@misty/ui/page/engine";
import type { JsonToolKind } from "@/features/spaces/rooms/json_room_tools";
import { pageCodec, pageMeta } from "./page_codec";

export const pageToolKind: JsonToolKind = {
  kind: "page",
  appId: "page",
  codec: pageCodec,
  scope: (doc) => [pageFragment(doc), pageMeta(doc)] as Y.AbstractType<unknown>[],
};
