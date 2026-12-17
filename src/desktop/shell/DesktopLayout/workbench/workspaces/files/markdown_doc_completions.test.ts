// Adapted from Orca 298e0587, editor/markdown/documents/markdown-doc-completions.test.ts
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { describe, expect, it } from "vitest";
import type { MarkdownDocument } from "./markdown_doc_links";
import {
  getMarkdownDocCompletionDocuments,
  getMarkdownDocCompletionMatches,
} from "./markdown_doc_completions";

describe("getMarkdownDocCompletionDocuments", () => {
  it("offers a note stored decomposed for a composed prefix and keeps its stored matches", () => {
    const note: MarkdownDocument = {
      relativePath: "notes/노트.md".normalize("NFD"),
      name: "노트".normalize("NFD"),
    };
    const cafe: MarkdownDocument = {
      relativePath: "café.md".normalize("NFD"),
      name: "café".normalize("NFD"),
    };
    const composedCafe: MarkdownDocument = {
      relativePath: "composed/café.md".normalize("NFC"),
      name: "café".normalize("NFC"),
    };
    const docs = [note, cafe, composedCafe];

    expect(getMarkdownDocCompletionDocuments(docs, "노".normalize("NFC"))).toEqual([note]);
    // The stored spelling still matches its base letters, as before.
    expect(getMarkdownDocCompletionDocuments(docs, "cafe")).toEqual([cafe]);
    // A decomposed query still matches a composed document.
    expect(getMarkdownDocCompletionDocuments(docs, "café".normalize("NFD"))).toEqual([
      cafe,
      composedCafe,
    ]);
    expect(getMarkdownDocCompletionDocuments(docs, "")).toEqual([cafe, composedCafe, note]);

    expect(getMarkdownDocCompletionMatches(docs, "")).toEqual([
      expect.objectContaining({
        document: cafe,
        filterText: `${cafe.name} ${"café".normalize("NFC")}`,
      }),
      expect.objectContaining({
        document: composedCafe,
        filterText: composedCafe.name,
      }),
      expect.objectContaining({
        document: note,
        filterText: `${note.name} ${"노트".normalize("NFC")}`,
      }),
    ]);
  });

  it("prefers a POSIX name with a literal backslash over folding it into a slash path", () => {
    const literal: MarkdownDocument = {
      relativePath: "notes\\2024.md",
      name: "notes\\2024",
    };
    const slashed: MarkdownDocument = {
      relativePath: "notes/2024.md",
      name: "2024",
    };

    expect(getMarkdownDocCompletionDocuments([literal, slashed], "notes\\")).toEqual([literal]);
    // A Windows-spelled prefix still finds the slash path when no name contains a backslash.
    expect(getMarkdownDocCompletionDocuments([slashed], "notes\\")).toEqual([slashed]);
  });
});
