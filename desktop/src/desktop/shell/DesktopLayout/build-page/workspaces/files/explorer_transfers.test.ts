import { describe, expect, it } from "vitest";
import { extractDroppedFilePaths, planCrossCheckoutTransfer } from "./explorer_transfers";

describe("explorer_transfers", () => {
  it("extracts, decodes, deduplicates, and filters OS dropped file paths", () => {
    const paths = extractDroppedFilePaths({
      paths: ["/Users/dev/a.ts", "/Users/dev/../etc/passwd", "relative/file.ts"],
      uriList: [
        "# comment",
        "file:///Users/dev/a.ts",
        "file:///Users/dev/my%20doc.md",
        "https://example.com/nope.txt",
        "file://remote-host/share/file.txt",
      ].join("\n"),
      filePaths: ["/Users/dev/b.ts", "/Users/dev/bad\0path"],
    });
    expect(paths).toEqual(["/Users/dev/a.ts", "/Users/dev/b.ts", "/Users/dev/my doc.md"]);
  });

  it("plans cross-checkout copy/move transfers and rejects unsafe targets", () => {
    const plan = planCrossCheckoutTransfer({
      sourceRoot: "/Users/dev/repo-a/",
      targetRoot: "/Users/dev/repo-b",
      relativePaths: ["src/app.ts", "docs/readme.md"],
      mode: "move",
      existingTargetPaths: new Set(["docs/readme.md"]),
    });
    expect(plan).toEqual([
      {
        from: "/Users/dev/repo-a/src/app.ts",
        to: "/Users/dev/repo-b/src/app.ts",
        mode: "move",
        conflict: false,
      },
      {
        from: "/Users/dev/repo-a/docs/readme.md",
        to: "/Users/dev/repo-b/docs/readme.md",
        mode: "move",
        conflict: true,
      },
    ]);

    expect(() =>
      planCrossCheckoutTransfer({
        sourceRoot: "/Users/dev/repo-a",
        targetRoot: "/Users/dev/repo-a",
        relativePaths: ["a.ts"],
        mode: "copy",
      }),
    ).toThrow(/different target checkout/i);

    expect(() =>
      planCrossCheckoutTransfer({
        sourceRoot: "/Users/dev/repo-a",
        targetRoot: "/Users/dev/repo-b",
        relativePaths: [".git/config"],
        mode: "copy",
      }),
    ).toThrow(/Unsafe transfer path/i);

    expect(() =>
      planCrossCheckoutTransfer({
        sourceRoot: "/Users/dev/repo-a",
        targetRoot: "/Users/dev/repo-b",
        relativePaths: ["../secret.env"],
        mode: "move",
      }),
    ).toThrow(/Unsafe transfer path/i);
  });
});
