import { normalizeAPIBaseUrl, withDefaultAPIPath } from "@/api/client/base_url";
import { describe, expect, it } from "vitest";

describe("API base URL contract", () => {
  it("preserves versioned API bases", () => {
    expect(withDefaultAPIPath(normalizeAPIBaseUrl("https://api.mistysys.com/v1/"))).toBe(
      "https://api.mistysys.com/v1",
    );
  });

  it("moves older origin-only and /api settings to /v1", () => {
    expect(withDefaultAPIPath(normalizeAPIBaseUrl("http://localhost:8081"))).toBe(
      "http://localhost:8081/v1",
    );
    expect(withDefaultAPIPath(normalizeAPIBaseUrl("https://mistysys.com/api/"))).toBe(
      "https://mistysys.com/v1",
    );
  });
});
