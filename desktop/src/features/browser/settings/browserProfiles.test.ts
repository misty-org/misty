import { describe, expect, it, vi } from "vitest";
import {
  generateDataStoreIdentifier,
  importBrowserCookies,
  isValidDataStoreIdentifier,
  listCookieBrowserSources,
} from "./browserProfiles";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@api/native/invoke", () => ({ invoke: mocks.invoke }));

describe("browser_profiles", () => {
  it("generates exact 64-char lowercase hex WebKit store identifiers", () => {
    const id = generateDataStoreIdentifier();
    expect(isValidDataStoreIdentifier(id)).toBe(true);
    expect(isValidDataStoreIdentifier("../private")).toBe(false);
    expect(isValidDataStoreIdentifier("A".repeat(64))).toBe(false);
    expect(isValidDataStoreIdentifier("0".repeat(63))).toBe(false);
  });

  it("invokes browser_cookies_sources and browser_cookies_import", async () => {
    mocks.invoke.mockResolvedValueOnce([]);
    await listCookieBrowserSources();
    expect(mocks.invoke).toHaveBeenCalledWith("browser_cookies_sources");

    mocks.invoke.mockResolvedValueOnce({
      sourceId: "chrome",
      browser: "Chrome",
      imported: 5,
      skipped: 0,
      domains: ["example.com"],
    });
    const res = await importBrowserCookies({
      sourceId: "chrome",
      profileId: "0".repeat(64),
      domains: ["example.com"],
    });
    expect(res.imported).toBe(5);
    expect(mocks.invoke).toHaveBeenCalledWith("browser_cookies_import", {
      request: {
        sourceId: "chrome",
        profileId: "0".repeat(64),
        domains: ["example.com"],
      },
    });
  });
});
