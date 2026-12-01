import { describe, expect, it } from "vitest";
import { reportSystemError, systemErrorMessage } from "./system_errors";

describe("system errors", () => {
  it("scrubs infrastructure details from network failures", () => {
    expect(
      systemErrorMessage(
        new Error(
          "Could not reach https://dev-api.mistysys.com/v1/mail/threads?connection_id=connection_secret: Load failed",
        ),
      ),
    ).toBe("Misty could not reach the service. Check your connection and try again.");
  });

  it("names the same failure the same way", () => {
    const input = { scope: "inbox", title: "Inbox could not refresh", error: "Load failed" };
    expect(reportSystemError(input)).toBe(reportSystemError(input));
    expect(reportSystemError({ ...input, title: "Other" })).not.toBe(reportSystemError(input));
  });
});
