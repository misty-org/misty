import JSZip from "jszip";
import { describe, expect, it } from "vitest";
import {
  parseNotionZipExport,
  rewriteObsidianLinks,
  stripNotionUuid,
} from "./library_migration";

describe("library_migration", () => {
  it("strips Notion 32-hex UUID suffixes from files and folders", () => {
    expect(stripNotionUuid("Product Roadmap 1a2b3c4d5e6f7890abcdef1234567890.md")).toBe(
      "Product Roadmap.md",
    );
    expect(stripNotionUuid("Engineering 0123456789abcdef0123456789abcdef")).toBe("Engineering");
  });

  it("rewrites Obsidian wikilinks, embeds, and relative Markdown links", () => {
    const titles = new Map([
      ["architecture", "Architecture"],
      ["notes/roadmap", "Roadmap"],
    ]);
    const input =
      "See [[Architecture]] and [[notes/roadmap|Q1 Plan]] plus ![[diagram.png]] and [Guide](./Setup%201a2b3c4d5e6f7890abcdef1234567890.md).";
    const result = rewriteObsidianLinks(input, titles);
    expect(result).toContain("**Architecture**");
    expect(result).toContain("**Q1 Plan**");
    expect(result).toContain("![diagram.png](diagram.png)");
    expect(result).toContain("**Guide**");
    expect(result).not.toContain("[[");
  });

  it("extracts Notion zip exports with hierarchy, CSV tables, and stripped UUIDs", async () => {
    const zip = new JSZip();
    zip.file(
      "Engineering 0123456789abcdef0123456789abcdef/Specs 11111111222222223333333344444444.md",
      "# Specs\nSee [Runbook](./Runbook%20aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.md)",
    );
    zip.file(
      "Engineering 0123456789abcdef0123456789abcdef/Roadmap aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.csv",
      "Name,Status\nLaunch,Done",
    );
    zip.file("__MACOSX/ignored.md", "skip me");

    const bytes = await zip.generateAsync({ type: "uint8array" });
    const nodes = await parseNotionZipExport(bytes);
    expect(nodes).toHaveLength(2);
    const page = nodes.find((n) => n.kind === "page");
    const sheet = nodes.find((n) => n.kind === "sheet");
    expect(page?.title).toBe("Specs");
    expect(page?.folderParts).toEqual(["Engineering"]);
    expect(page?.markdown).toContain("**Runbook**");
    expect(sheet?.title).toBe("Roadmap");
    expect(sheet?.csvText).toContain("Launch,Done");
  });
});
