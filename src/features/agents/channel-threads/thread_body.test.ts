import { describe, expect, it } from "vitest";
import {
  byteSize,
  decodeBody,
  personBody,
  shrinkToFit,
  threadPromptLengthError,
  threadTitle,
} from "./thread_body";

describe("a thread's plain bodies", () => {
  it("reads a body only when the server sent an object", () => {
    expect(decodeBody<{ v: 1; text: string }>({ v: 1, text: "hi" })).toEqual({ v: 1, text: "hi" });
    expect(decodeBody(null)).toBeNull();
    expect(decodeBody("text")).toBeNull();
    expect(decodeBody([1, 2])).toBeNull();
  });

  it("measures a body as the JSON it sends", () => {
    expect(byteSize({ text: "é" })).toBe(JSON.stringify({ text: "é" }).length + 1);
  });

  it("counts escaped JSON and multibyte characters against the server byte limit", () => {
    const remaining = 64 * 1024 - byteSize(personBody(""));
    const full = "x".repeat(remaining);
    expect(threadPromptLengthError(full)).toBeUndefined();
    expect(threadPromptLengthError(full + "a")).toContain("1 byte over");
    expect(threadPromptLengthError(full + "\n")).toContain("2 bytes over");
    expect(threadPromptLengthError(full + "🎉")).toContain("4 bytes over");
  });

  it("preserves task links and counts them when editing the queue", () => {
    const previous = {
      v: 1,
      text: "old",
      coreTask: { taskId: "task", coreSpaceId: "space", requestedBy: "me" },
    };
    expect(personBody("new", previous)).toEqual({ ...previous, text: "new" });
    expect(
      threadPromptLengthError("x".repeat(64 * 1024 - byteSize(personBody(""))), previous),
    ).toContain("over");
  });

  it("shortens long strings until a body fits its budget", () => {
    const body = { v: 1, text: "x".repeat(50_000) };
    const fitted = shrinkToFit(body, 10_000);
    expect(fitted && byteSize(fitted)).toBeLessThanOrEqual(10_000);
    expect(shrinkToFit(body, 10)).toBeNull();
  });

  it("keeps a title within what the server takes", () => {
    expect(threadTitle("  Pricing audit  ")).toBe("Pricing audit");
    expect(threadTitle("a".repeat(300))).toHaveLength(200);
  });
});
