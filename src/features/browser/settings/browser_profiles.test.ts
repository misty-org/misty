import { describe, expect, it, vi } from "vitest";
import {
  browserProfileScope,
  cloneBrowserProfile,
  createBrowserProfile,
  generateDataStoreIdentifier,
  getBrowserProfiles,
  importBrowserCookies,
  isValidDataStoreIdentifier,
  listCookieBrowserSources,
  recordProfileCookieImport,
  removeBrowserProfile,
  renameBrowserProfile,
} from "./browser_profiles";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));

describe("browser_profiles", () => {
  it("generates exact 64-char lowercase hex WebKit store identifiers", () => {
    const id = generateDataStoreIdentifier();
    expect(isValidDataStoreIdentifier(id)).toBe(true);
    expect(isValidDataStoreIdentifier("../private")).toBe(false);
    expect(isValidDataStoreIdentifier("A".repeat(64))).toBe(false);
    expect(isValidDataStoreIdentifier("0".repeat(63))).toBe(false);
  });

  it("scopes profiles per account/profile and supports create, clone, rename, cookie meta, and remove", () => {
    const scopeA = browserProfileScope("acct-1", "prof-a");
    const scopeB = browserProfileScope("acct-2", "prof-a");

    const work = createBrowserProfile(scopeA, "Work");
    expect(isValidDataStoreIdentifier(work.dataStoreIdentifier)).toBe(true);
    expect(getBrowserProfiles(scopeB)).toEqual([]);

    expect(() => createBrowserProfile(scopeA, "work")).toThrow(/already exists/i);

    recordProfileCookieImport(scopeA, work.id, {
      sourceId: "chrome-default",
      browser: "Chrome",
      imported: 14,
      importedAt: 1000,
      domains: ["github.com"],
    });

    const cloned = cloneBrowserProfile(scopeA, work.id);
    expect(cloned.name).toBe("Work copy");
    expect(cloned.clonedFromId).toBe(work.id);
    expect(cloned.dataStoreIdentifier).not.toBe(work.dataStoreIdentifier);
    expect(cloned.lastCookieImport?.domains).toEqual(["github.com"]);

    renameBrowserProfile(scopeA, cloned.id, "Staging");
    expect(getBrowserProfiles(scopeA).find((p) => p.id === cloned.id)?.name).toBe("Staging");

    removeBrowserProfile(scopeA, cloned.id);
    removeBrowserProfile(scopeA, work.id);
    expect(getBrowserProfiles(scopeA)).toEqual([]);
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
