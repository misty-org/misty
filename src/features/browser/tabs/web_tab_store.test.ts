import { beforeEach, describe, expect, it, vi } from "vitest";

const savedKey = "misty.web-tabs";

async function freshStore() {
  vi.resetModules();
  return import("./web_tab_store");
}

beforeEach(() => window.localStorage.clear());

describe("web tab store", () => {
  it("opens a new tab on Google unless given an address", async () => {
    const store = await freshStore();
    const home = store.ensureWebTab("web-aaaaaaaa");
    expect(home).toMatchObject({
      url: "https://www.google.com/",
      scopeId: "web-scope-web-aaaaaaaa",
      viewId: "",
      fresh: true,
      zoom: 1,
    });
    expect(store.ensureWebTab("web-bbbbbbbb", "https://example.com/").url).toBe(
      "https://example.com/",
    );
    expect(store.ensureWebTab("web-aaaaaaaa", "https://other.com/")).toBe(home);
  });

  it("finds a tab by its page", async () => {
    const store = await freshStore();
    store.ensureWebTab("web-aaaaaaaa");
    store.updateWebTab("web-aaaaaaaa", { viewId: "page-1" });
    expect(store.webTabOfView("page-1")?.id).toBe("web-aaaaaaaa");
    expect(store.webTabOfView("")).toBeUndefined();
    expect(store.webTabOfView("page-2")).toBeUndefined();
  });

  it("ignores changes to a tab that isn't open and forgets a dropped one", async () => {
    const store = await freshStore();
    store.updateWebTab("missing", { title: "x" });
    expect(store.webTab("missing")).toBeUndefined();
    store.ensureWebTab("web-aaaaaaaa");
    store.dropWebTab("web-aaaaaaaa");
    expect(store.webTab("web-aaaaaaaa")).toBeUndefined();
  });

  it("remembers a tab's address and title for the next start", async () => {
    const first = await freshStore();
    first.ensureWebTab("web-aaaaaaaa");
    first.updateWebTab("web-aaaaaaaa", { url: "https://example.com/", title: "Example" });
    first.updateWebTab("web-aaaaaaaa", { loading: true });
    expect(JSON.parse(window.localStorage.getItem(savedKey)!)).toEqual([
      { id: "web-aaaaaaaa", url: "https://example.com/", title: "Example" },
    ]);
    const second = await freshStore();
    expect(second.ensureWebTab("web-aaaaaaaa")).toMatchObject({
      url: "https://example.com/",
      title: "Example",
      fresh: false,
    });
  });

  it("keeps only the last 60 tabs it remembers", async () => {
    const store = await freshStore();
    for (let index = 0; index < 65; index += 1) {
      const id = `web-${String(index).padStart(8, "0")}`;
      store.ensureWebTab(id);
      store.updateWebTab(id, { title: `Tab ${index}` });
    }
    const kept = JSON.parse(window.localStorage.getItem(savedKey)!) as { id: string }[];
    expect(kept).toHaveLength(60);
    expect(kept[0]!.id).toBe("web-00000005");
  });

  it("starts empty when what it remembered is broken", async () => {
    window.localStorage.setItem(savedKey, "{not json");
    const store = await freshStore();
    expect(store.ensureWebTab("web-aaaaaaaa").fresh).toBe(true);
    window.localStorage.setItem(
      savedKey,
      JSON.stringify([{ id: 4 }, { id: "web-cccccccc", url: "https://c.com/" }]),
    );
    const again = await freshStore();
    expect(again.ensureWebTab("web-cccccccc")).toMatchObject({ url: "https://c.com/", title: "" });
  });
});
