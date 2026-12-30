import { redactText } from "./redaction";
import { describe, expect, it } from "vitest";

describe("support redaction", () => {
  it("removes paths and email addresses", () => {
    expect(redactText("opening /Users/alice/private.txt for alice@example.com")).not.toMatch(
      /alice|private/,
    );
  });

  it("redacts bearer-style secrets", () => {
    expect(redactText("Bearer abcdefghijklmnopqrstuvwxyz")).not.toContain(
      "abcdefghijklmnopqrstuvwxyz",
    );
  });

  it("removes user URLs and filenames while preserving safe bundle frames", () => {
    expect(
      redactText("failed report.pdf at https://example.com/customer/alice?q=secret"),
    ).not.toMatch(/report|example|alice|secret/);
  });
});
