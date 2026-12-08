import { describe, expect, it } from "vitest";
import { matching, sortedApps, wordsMatch } from "./explore_index";
import { pageOf } from "./explore_view";

const app = (name: string, maker: string) => ({ name, maker });

describe("explore index helpers", () => {
  it("orders apps by name or maker, and keeps the registry's order by default", () => {
    const items = [app("Beta", "zed"), app("Alpha", "amy"), app("Gamma", "amy")];
    const names = (sort: "popular" | "name" | "maker") =>
      sortedApps(items, sort).map((one) => one.name);
    expect(names("popular")).toEqual(["Beta", "Alpha", "Gamma"]);
    expect(names("name")).toEqual(["Alpha", "Beta", "Gamma"]);
    expect(names("maker")).toEqual(["Alpha", "Gamma", "Beta"]);
  });

  it("matches every word of a search, in any field", () => {
    expect(wordsMatch("pdf merge", "PDF tools", "Merge files")).toBe(true);
    expect(wordsMatch("pdf video", "PDF tools", "Merge files")).toBe(false);
    expect(wordsMatch("  ", "anything")).toBe(true);
    const apps = [app("Krita", "KDE"), app("Penpot", "Kaleidos")];
    expect(matching(apps, "kde", (one) => [one.maker])).toEqual([app("Krita", "KDE")]);
  });

  it("opens the apps for any old tab, and Installed for its own", () => {
    expect(pageOf(null)).toBe("apps");
    expect(pageOf("skills")).toBe("apps");
    expect(pageOf("engines")).toBe("apps");
    expect(pageOf("updates")).toBe("mine");
    expect(pageOf("mine")).toBe("mine");
  });
});
