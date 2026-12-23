import { createPort } from "@/shared/lib/seams";
import type { CanvasIndexEntry } from "./canvas_index";

export const canvasLinksIndexerPort =
  createPort<(state: Uint8Array) => Promise<CanvasIndexEntry>>("canvasLinksIndexer");
