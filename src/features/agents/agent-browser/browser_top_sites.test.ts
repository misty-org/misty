import { expect, it } from "vitest";
import { rankBrowserTopSites } from "./browser_top_sites";

it("orders visited pages by frequency and age, excludes agent-only and sensitive pages and caps tiles", () => {
  const now = Date.now();
  const page = {
    url: "https://a.test/docs",
    title: "A",
    visitCount: 1,
    lastVisitedAt: now,
    byPerson: true,
  };
  const results = rankBrowserTopSites(
    [
      page,
      { ...page, url: "https://b.test/", visitCount: 6, lastVisitedAt: now - 3600000 },
      { ...page, url: "https://agent.test/", byPerson: false },
      ...[
        "http://127.0.0.2",
        "http://[::1]/",
        "http://intranet/",
        "https://a.test/secret?token=x",
        "https://a.test/docs#key",
        "https://name@a.test",
        "http://local.localhost/",
      ].map((url) => ({ ...page, url, visitCount: 50 })),
      ...Array.from({ length: 9 }, (_, index) => ({
        ...page,
        url: "https://extra.test/" + index,
        lastVisitedAt: now - 100_000_000,
      })),
    ],
    now,
  );
  expect(results).toHaveLength(8);
  expect(results.slice(0, 2).map(({ title, url }) => [title, url])).toEqual([
    ["A", "https://b.test/"],
    ["A", "https://a.test/docs"],
  ]);
});
