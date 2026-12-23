import { describe, expect, it, vi } from "vitest";

vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({ MistyMarkdown: () => null }));

import { normalizePathSegments, resolveMarkdownLinkPath } from "./MarkdownPreview";

describe("Markdown preview links", () => {
  it("resolves a relative file link next to the document", () => {
    expect(resolveMarkdownLinkPath("./docs/a.md", "/w/README.md")).toBe("/w/docs/a.md");
    expect(resolveMarkdownLinkPath("../b.png#top", "/w/docs/x.md")).toBe("/w/b.png");
    expect(resolveMarkdownLinkPath("c%20d.md", "/w/x.md")).toBe("/w/c d.md");
  });

  it("keeps every path of a file on another computer on that computer", () => {
    const file = "ssh:box:/srv/site/docs/a.md";
    expect(resolveMarkdownLinkPath("../b.png", file)).toBe("ssh:box:/srv/site/b.png");
    expect(resolveMarkdownLinkPath("/etc/b.png", file)).toBe("ssh:box:/etc/b.png");
    expect(resolveMarkdownLinkPath("../../../../../b.png", file)).toBe("ssh:box:/b.png");
  });

  it("leaves URLs, anchors and folders to something else", () => {
    for (const href of [
      "https://example.com/a.md",
      "mailto:a@b.c",
      "#section",
      "./docs/",
      "file:///etc/hosts",
    ]) {
      expect(resolveMarkdownLinkPath(href, "/w/README.md")).toBeNull();
    }
  });

  it("normalizes dot segments without climbing above an absolute root", () => {
    expect(normalizePathSegments("/w/./a/../b.md")).toBe("/w/b.md");
    expect(normalizePathSegments("/../a.md")).toBe("/a.md");
    expect(normalizePathSegments("a/../../b.md")).toBe("../b.md");
  });
});
