import { describe, expect, it } from "vitest";
import * as Y from "yjs";
import {
  artifactDisplayTitle,
  artifactVisualKind,
} from "@/features/spaces/artifacts/artifact_kinds";
import { roomKinds, roomOf } from "@/features/spaces/rooms/room_kinds";
import {
  ELEMENTS_MAP,
  loadWhiteboard,
  saveWhiteboard,
  type StoredElement,
} from "./whiteboard_codec";

describe("whiteboard codec", () => {
  it("loads starter JSON and round-trips Excalidraw elements through Yjs", () => {
    const doc = new Y.Doc();
    loadWhiteboard(doc, roomKinds.whiteboard.starter);
    expect(doc.getMap(ELEMENTS_MAP).size).toBe(0);

    const map = doc.getMap<StoredElement>(ELEMENTS_MAP);
    map.set("box-1", {
      id: "box-1",
      type: "rectangle",
      x: 40,
      y: 60,
      width: 180,
      height: 100,
      isDeleted: false,
    });
    map.set("gone-1", {
      id: "gone-1",
      type: "rectangle",
      x: 0,
      y: 0,
      width: 10,
      height: 10,
      isDeleted: true,
    });

    const serialized = saveWhiteboard(doc);
    const copy = new Y.Doc();
    loadWhiteboard(copy, serialized);
    expect(copy.getMap(ELEMENTS_MAP).has("box-1")).toBe(true);
    expect(copy.getMap(ELEMENTS_MAP).has("gone-1")).toBe(false);
  });

  it("registers .excalidraw, .board, and .whiteboard artifacts", () => {
    expect(roomOf({ name: "Architecture.excalidraw" })).toBe("whiteboard");
    expect(roomOf({ name: "Sketch.board" })).toBe("whiteboard");
    expect(
      artifactVisualKind({
        name: "Architecture.excalidraw",
        mime: "application/vnd.excalidraw+json",
      }),
    ).toBe("whiteboard");
    expect(artifactDisplayTitle("Architecture.excalidraw")).toBe("Architecture");
  });
});
