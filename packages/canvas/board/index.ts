// The whiteboard block's data model (no views): shapes under the document's `boards` root.
// What the block-document editor needs from it; the rest of this folder is the board's engine.
export { createBoard, readShapes, getBoardMap, boardsRoot, BOARD_PRESETS, BOARD_ORIGIN } from "./model";
export type { BoardPreset, Shape, ShapeType } from "./model";
export { exportBoardSvg, exportBoardPng } from "./export";
export { resolveArrow, syncBoundArrows, snapTarget, ANCHORS } from "./connectors";
export type { Anchor, Binding, ArrowRoute } from "./connectors";
export { MAX_INLINE_IMAGE } from "./images";
