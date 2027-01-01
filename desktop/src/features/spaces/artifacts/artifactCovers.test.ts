import { afterEach, describe, expect, it, vi } from "vitest";
import { roomKinds } from "@features/spaces/rooms/roomKinds";
import { newNote } from "@features/spaces/note/noteEngine";
import { saveNote } from "@features/spaces/note/noteCodec";
import { coverKind, drawCover } from "./artifactCovers";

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
  it("uses the filename for an empty note and its words for a written one", async () => {
    const ctx = drawing();
    const file = { name: "Project.page" };
    await drawCover("page", file, new Blob([roomKinds.page.starter]));
    expect(ctx.fillText.mock.calls.map(([text]) => text)).toEqual(["Project"]);
    ctx.fillText.mockClear();
    const doc = newNote("Roadmap", [
      { type: "row", content: [{ type: "line", content: [{ type: "text", text: "Next steps" }] }] },
    ]);
    await drawCover("page", file, new Blob([saveNote(doc)]));
    doc.destroy();
    expect(ctx.fillText.mock.calls.map(([text]) => text)).toEqual(["Roadmap", "Next steps"]);
  });
});
