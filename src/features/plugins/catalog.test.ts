// @vitest-environment node
import { createHash } from "node:crypto";
import { afterEach, expect, it, vi } from "vitest";
import { pluginCatalogReleaseEntry } from "@plugin-protocol/plugins/catalog/plugin-catalog-release";
import { inspect } from "./manifest";
import { change, restore } from "./library";
import {
  CATALOG_SOURCES,
  PLUGIN_KILL_LIST_URL,
  browseCatalog,
  catalogEntries,
  downloadRelease,
  fetchKillList,
  treeDigest,
} from "./api/catalog";

const root = "plugins/notes";
const name = "stablyai.notes";
const text = JSON.stringify({
  manifestVersion: 2,
  execution: "data",
  id: "notes",
  name: "Notes",
  version: "1.0.0",
  engines: { orca: ">=1.4.250" },
  capabilities: [],
  contributes: {
    newFiles: [{ id: "note", title: "New note", extension: ".md", template: "a/start.md" }],
  },
});
const sources = new Map([
  ["a/start.md", "# ☁\n"],
  ["a.txt", "metadata"],
  ["orca-plugin.json", text],
]);
const hash = createHash("sha256").update("orca-plugin-tree-v1\0");
for (const pair of sources) {
  for (const value of pair) {
    const frame = Buffer.alloc(8);
    frame.writeBigUInt64BE(BigInt(Buffer.byteLength(value)));
    hash.update(frame).update(value);
  }
}
const pin = { commit: "a".repeat(40), contentHash: hash.digest("hex") };
const release = pluginCatalogReleaseEntry(inspect(text).manifest, pin)!;
const source = {
  kind: "git",
  url: "https://github.com/stablyai/orca-plugins.git",
  ref: "main",
  path: root,
};
const plugin = { id: name, source, releases: [release] };
const listing = { catalogVersion: 2, name: "Plugins", owner: "stablyai", plugins: [plugin] };
const tree = Array.from(sources, ([path, data]) => ({
  path: root + "/" + path,
  mode: "100644",
  type: "blob",
  size: Buffer.byteLength(data),
}));
const signal = new AbortController().signal;
function mockFiles(items = tree, contents = sources) {
  const read = vi.fn(async (url: string, options: RequestInit) => {
    expect(options).toMatchObject({
      credentials: "omit",
      redirect: "error",
      referrerPolicy: "no-referrer",
    });
    if (url.endsWith("main/orca-catalog.json")) return Response.json(listing);
    if (
      url.startsWith("https://api.github.com/repos/stablyai/orca-plugins/git/trees/" + pin.commit)
    )
      return Response.json({ tree: items, truncated: false });
    const prefix =
      "https://raw.githubusercontent.com/stablyai/orca-plugins/" + pin.commit + "/" + root + "/";
    expect(url.startsWith(prefix)).toBe(true);
    return new Response(contents.get(url.slice(prefix.length)));
  });
  vi.stubGlobal("fetch", read);
  return read;
}
afterEach(() => vi.unstubAllGlobals());

it("matches Orca's length-framed depth-first digest, including UTF-8 byte lengths", async () => {
  const unordered = new Map(
    [...sources].reverse().map(([path, value]) => [path, new TextEncoder().encode(value)]),
  );
  expect(await treeDigest(unordered)).toBe(pin.contentHash);
});
it("opens a verified release for review and restores the same identity offline", async () => {
  const calls = mockFiles();
  const entries = await browseCatalog(signal);
  expect(entries.map((e) => e.key)).toEqual(["catalog.notes"]);
  expect(calls).toHaveBeenCalledTimes(1);
  const reviewed = await downloadRelease(entries[0], signal);
  expect(reviewed.pin).toEqual(pin);
  expect(reviewed.assets).toEqual({ "a/start.md": "# ☁\n" });
  expect(reviewed.key).not.toBe(inspect(text).key);
  const snapshot = restore({ revision: 2, state: change([], { install: reviewed }) });
  expect(snapshot.installed[0].release).toEqual(reviewed);
  expect(calls).toHaveBeenCalledTimes(5);
});
it("ignores worker releases, unknown publishers and listing-controlled repositories", () => {
  for (const item of [
    { ...plugin, releases: [{ ...release, execution: "trusted-worker" }] },
    { ...plugin, id: "other.notes" },
    { ...plugin, source: { ...source, url: "https://example.test/repo.git" } },
  ]) {
    expect(catalogEntries({ ...listing, plugins: [item] })).toEqual([]);
  }
});
it("rejects mismatched bytes, revision claims or truncated responses", async () => {
  mockFiles(tree, new Map(sources).set("a.txt", "metadata".toUpperCase()));
  const item = catalogEntries(listing)[0];
  await expect(downloadRelease(item, signal)).rejects.toThrow(/differ/);
  mockFiles();
  await expect(
    downloadRelease({ ...item, release: { ...item.release, version: "2.0.0" } }, signal),
  ).rejects.toThrow(/manifest/);
  mockFiles(tree, new Map(sources).set("a.txt", "short"));
  await expect(downloadRelease(item, signal)).rejects.toThrow(/Incomplete/);
});
it("rejects symlinks, path aliases and oversized files before requesting any blobs", async () => {
  const item = catalogEntries(listing)[0];
  for (const patch of [
    { mode: "120000" },
    { path: root + "/../outside" },
    { path: tree[0].path.toUpperCase().replace("PLUGINS/NOTES", root) },
    { size: 52_428_801 },
  ]) {
    const read = mockFiles([...tree, { ...tree[0], ...patch }]);
    await expect(downloadRelease(item, signal)).rejects.toThrow();
    expect(read).toHaveBeenCalledTimes(1);
  }
});
it("filters kill-listed releases, enforces opt-in for executables/community, and rejects far-future kill-lists", async () => {
  const killList = {
    version: 1 as const,
    generatedAt: new Date().toISOString(),
    plugins: [{ pluginKey: name, reason: "Compromised release" }],
  };
  expect(catalogEntries(listing, { killList })).toEqual([]);
  await expect(downloadRelease(catalogEntries(listing)[0]!, signal, { killList })).rejects.toThrow(
    /revoked: Compromised release/,
  );

  // Far-future kill-list is rejected
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      expect(url).toBe(PLUGIN_KILL_LIST_URL);
      return Response.json({
        version: 1,
        generatedAt: new Date(Date.now() + 10 * 24 * 60 * 60 * 1000).toISOString(),
        plugins: [],
      });
    }),
  );
  await expect(fetchKillList(signal)).rejects.toThrow(/future/);
  vi.unstubAllGlobals();

  // Opt-in official executables flag requires consent metadata
  const execPlugin = {
    ...plugin,
    releases: [{ ...release, execution: "trusted-worker" as const }],
  };
  expect(catalogEntries({ ...listing, plugins: [execPlugin] })).toEqual([]);
  const optedIn = catalogEntries(
    { ...listing, plugins: [execPlugin] },
    { includeExecutables: true },
  );
  expect(optedIn).toHaveLength(1);
  expect(optedIn[0]?.requiresConsent).toBe(true);
  expect(optedIn[0]?.elevatedTrust).toBe(true);

  // Community catalog requires allowCommunity and rejects reserved publishers
  const communityDoc = {
    catalogVersion: 2,
    name: "Community",
    owner: "stablyai",
    plugins: [
      {
        id: "alice.notes",
        source: { kind: "git", url: CATALOG_SOURCES.community.gitUrl, ref: "main", path: root },
        releases: [release],
      },
      {
        id: "stablyai.spoof",
        source: { kind: "git", url: CATALOG_SOURCES.community.gitUrl, ref: "main", path: root },
        releases: [release],
      },
    ],
  };
  expect(catalogEntries(communityDoc, { source: "community" })).toEqual([]);
  const comm = catalogEntries(communityDoc, { source: "community", allowCommunity: true });
  expect(comm.map((c) => c.key)).toEqual(["community.alice.notes"]);
  expect(comm[0]?.requiresConsent).toBe(true);
});

it.runIf(process.env.MISTY_TEST_PLUGIN_CATALOG === "1")(
  "verifies a pinned release against the public catalog without installing it",
  async () => {
    const entries = await browseCatalog(signal);
    const theme = entries.find((e) => e.release.contributes?.some((c) => c.kind === "themes"))!;
    const checked = await downloadRelease(theme, signal);
    expect(checked.palettes.length).toBeGreaterThan(0);
    expect(checked.pin?.contentHash).toBe(theme.release.contentHash);
    const gleam = entries.find((e) => e.id === "stablyai.orca-gleam")!;
    expect(gleam).toBeDefined();
    const grammar = await downloadRelease(gleam, signal);
    expect(grammar.syntaxes[0]).toMatchObject({
      scopeName: "source.gleam",
      extensions: [".gleam"],
    });
    expect(grammar.pin?.contentHash).toBe(gleam.release.contentHash);
    const icons = entries.find((e) => e.id === "stablyai.orca-minimal-icons")!;
    const pack = await downloadRelease(icons, signal);
    expect(pack.palettes[0]?.icons?.svgs.length).toBeGreaterThan(0);
    expect(pack.pin?.contentHash).toBe(icons.release.contentHash);
  },
  45000,
);
