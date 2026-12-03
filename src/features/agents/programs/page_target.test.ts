import { describe, expect, it, vi } from "vitest";
import { pageTarget } from "./page_target";

const finder = (matches: string[] | undefined, url?: string) =>
  vi.fn(async () => ({ matches, ...(url ? { url } : {}) }));

describe("pageTarget", () => {
  it("takes no target as nothing and a ref as itself", async () => {
    const operate = finder([]);
    await expect(pageTarget(operate, "t", undefined)).resolves.toEqual({});
    await expect(pageTarget(operate, "t", null)).resolves.toEqual({});
    await expect(pageTarget(operate, "t", "e12")).resolves.toEqual({ ref: "e12" });
    await expect(pageTarget(operate, "t", "- button Buy [ref=e3]")).resolves.toEqual({ ref: "e3" });
    await expect(pageTarget(operate, "t", { ref: "e5" })).resolves.toEqual({ ref: "e5" });
    expect(operate).not.toHaveBeenCalled();
  });

  it("turns a role and name into a locator", async () => {
    const operate = finder([]);
    await expect(
      pageTarget(operate, "t", { role: "button", name: "Save", index: 2 }),
    ).resolves.toEqual({
      locator: { role: "button", name: "Save", index: 2 },
    });
    await expect(pageTarget(operate, "t", { role: "link" })).resolves.toEqual({
      locator: { role: "link", name: "" },
    });
  });

  it("finds words on the page and uses the first ref", async () => {
    const operate = finder(["no ref here", "- link Next [ref=e9]"]);
    await expect(pageTarget(operate, "tab", { label: "Next" })).resolves.toEqual({ ref: "e9" });
    expect(operate).toHaveBeenCalledWith("browser.find", "tab", { query: "Next", limit: 3 });
  });

  it("says nothing matched, naming the page", async () => {
    await expect(pageTarget(finder([], "https://a.test/"), "t", "Missing")).rejects.toThrow(
      'Nothing on https://a.test/ matches "Missing"',
    );
    await expect(pageTarget(finder(undefined), "t", { text: "Gone" })).rejects.toThrow(
      'Nothing on the page matches "Gone"',
    );
  });
});
