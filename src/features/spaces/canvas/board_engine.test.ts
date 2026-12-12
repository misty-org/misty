import { describe, expect, it } from "vitest";
import * as Y from "yjs";
import {
  addShape,
  createBoard,
  getBoardMap,
  readShapes,
  updateShape,
} from "@canvas-engine/board/model";
import { resolveArrow } from "@canvas-engine/board/connectors";
import { alignMoves } from "@canvas-engine/board/ops";

describe("the canvas engine's boards", () => {
  it("keep shapes and bound arrows in a Yjs document that two people converge on", () => {
    const one = new Y.Doc();
    const board = createBoard(one, "blank");
    const a = addShape(one, board, { type: "rect", x: 0, y: 0, w: 100, h: 60 } as never);
    const b = addShape(one, board, { type: "rect", x: 300, y: 0, w: 100, h: 60 } as never);
    addShape(one, board, {
      type: "arrow",
      x: 0,
      y: 0,
      w: 0,
      h: 0,
      pts: [
        [0, 0],
        [1, 1],
      ],
      start: { shapeId: a, anchor: "right" },
      end: { shapeId: b, anchor: "left" },
    } as never);
    const two = new Y.Doc();
    Y.applyUpdate(two, Y.encodeStateAsUpdate(one));
    updateShape(two, board, b, { y: 120 });
    updateShape(one, board, a, { x: 20 });
    Y.applyUpdate(one, Y.encodeStateAsUpdate(two));
    Y.applyUpdate(two, Y.encodeStateAsUpdate(one));
    const shapes = readShapes(getBoardMap(one, board)!);
    expect(readShapes(getBoardMap(two, board)!)).toEqual(shapes);
    const byId = new Map(shapes.map((shape) => [shape.id, shape]));
    const arrow = shapes.find((shape) => shape.type === "arrow")!;
    const points = resolveArrow(arrow, byId);
    expect(points[0]).toEqual([120, 30]);
    expect(points[points.length - 1]).toEqual([300, 150]);
  });

  it("aligns picked shapes", () => {
    const shapes = [
      { id: "a", type: "rect", x: 10, y: 0, w: 50, h: 50 },
      { id: "b", type: "rect", x: 40, y: 100, w: 50, h: 50 },
    ] as never;
    expect(alignMoves(shapes, "left").map((move) => move.patch.x)).toEqual([10, 10]);
  });
});
