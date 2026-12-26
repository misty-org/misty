import { describe, expect, it } from "vitest";
import { agoText, extensionOf, fileKind, fileTitle, formatBytes, typeOfName } from "./file_kinds";

describe("fileKind", () => {
  it.each([
    ["Plan.DOCX", undefined, "docs"],
    ["Launch.canvas", undefined, "page"],
    ["Launch.page", undefined, "page"],
    ["Launch.notebook", undefined, "notebook"],
    ["Architecture.excalidraw", undefined, "whiteboard"],
    ["rows.csv", undefined, "sheets"],
    ["photo.heic", undefined, "image"],
    ["clip.m4v", undefined, "video"],
    ["notes.md", undefined, "note"],
    ["song.mp3", undefined, "file"],
    ["scan", "image/png", "image"],
    ["notes.txt", "image/png", "image"],
    ["photo.png", "application/octet-stream", "file"],
    [".md", undefined, "file"],
  ])("draws %s of type %s as %s", (name, type, kind) => {
    expect(fileKind(name, type)).toBe(kind);
  });
});

describe("names", () => {
  it("reads an extension and a type", () => {
    expect(extensionOf("a.b.PNG")).toBe("png");
    expect(extensionOf("trailing.")).toBe("");
    expect(typeOfName("a.svg")).toBe("image/svg+xml");
    expect(typeOfName("Makefile")).toBe("application/octet-stream");
  });

  it("drops only the extensions of what Misty makes", () => {
    expect(fileTitle("Plan.docx")).toBe("Plan");
    expect(fileTitle("photo.png")).toBe("photo.png");
    expect(fileTitle(".md")).toBe(".md");
  });
});

describe("sizes and times", () => {
  it("writes a size", () => {
    expect([0, 512, 1_500, 2_500_000].map(formatBytes)).toEqual([
      "0 B",
      "512 B",
      "1.5 KB",
      "2.5 MB",
    ]);
  });

  it("writes how long ago something was", () => {
    const now = Date.parse("2026-12-23T12:00:00Z");
    const ago = (minutes: number) => agoText(now - minutes * 60_000, now);
    expect([0, 5, 120, 24 * 60, 3 * 24 * 60].map(ago)).toEqual([
      "Just now",
      "5m ago",
      "2h ago",
      "Yesterday",
      "3d ago",
    ]);
    expect(ago(30 * 24 * 60)).toMatch(/23/);
    expect(agoText(Number.NaN, now)).toBe("");
  });
});
