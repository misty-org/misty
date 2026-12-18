import { describe, expect, it } from "vitest";
import {
  MAX_CONTEXT_CHIPS,
  sanitizeDraftContext,
  validateSharedThreadAttachments,
} from "./rich_draft_context";

describe("rich_draft_context", () => {
  it("sanitizes context records, caps at 8 chips, rejects traversal, and strips secret excerpts", () => {
    const input = [
      { kind: "file", id: "../etc/passwd", label: "bad" },
      {
        kind: "image-ocr",
        id: "img-1",
        label: "Screenshot",
        excerpt: "Error: token sk-live1234567890",
      },
      ...Array.from({ length: 10 }, (_, idx) => ({
        kind: "thread",
        id: `t-${idx}`,
        label: `Thread ${idx}`,
        excerpt: `Summary ${idx}`,
      })),
    ];

    const cleaned = sanitizeDraftContext(input);
    expect(cleaned).toHaveLength(MAX_CONTEXT_CHIPS);
    expect(cleaned[0]).toEqual({ kind: "image-ocr", id: "img-1", label: "Screenshot" });
    expect(cleaned.some((c) => c.id.includes(".."))).toBe(false);
  });

  it("enforces shared-thread attachment count and size limits", () => {
    expect(
      validateSharedThreadAttachments([
        { name: "a.md", size: 1024 },
        { name: "b.png", size: 2048 },
      ]),
    ).toEqual({ ok: true });

    expect(
      validateSharedThreadAttachments(
        Array.from({ length: 5 }, (_, i) => ({ name: `f${i}.txt`, size: 100 })),
      ).ok,
    ).toBe(false);

    expect(validateSharedThreadAttachments([{ name: "huge.bin", size: 20 * 1024 * 1024 }]).ok).toBe(
      false,
    );
  });
});
