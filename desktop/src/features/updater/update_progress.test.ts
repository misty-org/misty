import { describe, expect, it } from "vitest";

import { isNoReleaseError, readableUpdateError } from "./update_progress";

describe("update progress", () => {
  it("does not expose raw configuration or network errors", () => {
    expect(readableUpdateError(new Error("pubkey was not configured"))).toContain(
      "development build",
    );
    expect(readableUpdateError(new Error("network connection failed"))).toContain("update service");
    expect(readableUpdateError(new Error("secret internal failure"))).not.toContain("secret");
    expect(isNoReleaseError("Could not fetch a valid release JSON from the remote")).toBe(true);
    expect(isNoReleaseError(new Error("network connection failed"))).toBe(false);
  });
});
