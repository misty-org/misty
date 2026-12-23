import { afterEach, describe, expect, it, vi } from "vitest";
import * as Y from "yjs";
import { roomKinds } from "@/features/spaces/rooms/room_kinds";
import { saveCanvas, startCanvas } from "@/features/spaces/canvas/canvas_codec";
import { coverKind, drawCover } from "./artifact_covers";

afterEach(() => vi.restoreAllMocks());

function drawing() {
  const ctx = {
    fillRect: vi.fn(),
    strokeRect: vi.fn(),
    fillText: vi.fn(),
    measureText: (text: string) => ({ width: text.length * 10 }),
  };
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(
    ctx as unknown as CanvasRenderingContext2D,
  );
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation((callback) =>
    callback(new Blob(["preview"])),
  );
  return ctx;
}

describe("Library covers", () => {
  it.each(Object.values(roomKinds))("routes $kind to its renderer", ({ kind, extension, mime }) => {
    expect(coverKind({ name: "Demo." + extension, mime, size: 100 })).toBe(kind);
  });
  it.each(["csv", "tsv", "ods", "xlsm"])("renders %s as a spreadsheet", (extension) => {
    expect(
      coverKind({ name: "Data." + extension, mime: "application/octet-stream", size: 100 }),
    ).toBe("sheets");
  });
  it("draws the empty board without requiring scene elements", async () => {
    const ctx = drawing();
    await drawCover(
      "whiteboard",
      { name: "Draft.board" },
      new Blob([roomKinds.whiteboard.starter]),
    );
    expect(ctx.fillRect).toHaveBeenCalled();
  });
  it("uses the filename for an empty canvas and saved text for populated canvases", async () => {
    const ctx = drawing();
    const file = { name: "Project.canvas" };
    await drawCover("canvas", file, new Blob([roomKinds.canvas.starter]));
    expect(ctx.fillText.mock.calls.map(([text]) => text)).toEqual(["Project"]);
    ctx.fillText.mockClear();
    const doc = new Y.Doc();
    startCanvas(doc);
    doc.getMap("meta").set("title", "Roadmap");
    const paragraph = new Y.XmlElement("paragraph");
    doc.getXmlFragment("content").push([paragraph]);
    paragraph.push([new Y.XmlText("Next steps")]);
    await drawCover("canvas", file, new Blob([saveCanvas(doc)]));
    doc.destroy();
    expect(ctx.fillText.mock.calls.map(([text]) => text)).toEqual(["Roadmap", "Next steps"]);
  });
});
