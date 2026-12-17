// Adapted from Orca's catalog release selection and plugin-content-hash.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import {
  pluginCatalogSchema,
  selectPluginCatalogRelease,
} from "@plugin-protocol/plugins/catalog/plugin-catalog";
import {
  pluginCatalogReleaseError,
  type PluginCatalogRelease,
} from "@plugin-protocol/plugins/catalog/plugin-catalog-release";
import { OFFICIAL_MARKETPLACE_GIT_SOURCE } from "@plugin-protocol/plugins/catalog/plugin-marketplace";
import { PLUGIN_SCHEMA_NEWEST_SINCE } from "@plugin-protocol/plugins/installation/plugin-host-version";
import { isPluginRepositoryPath } from "@plugin-protocol/plugins/installation/plugin-path-safety";
import { loadPluginFolder } from "@/features/plugins/folder";

const repository = "stablyai/orca-plugins";
const raw = "https://raw.githubusercontent.com/" + repository + "/";
const maxSize = 50 * 1024 * 1024;
const encoder = new TextEncoder();
const decode = (bytes: Uint8Array) => new TextDecoder("utf-8", { fatal: true }).decode(bytes);
export type CatalogListing = {
  key: string;
  id: string;
  description?: string;
  root: string;
  release: PluginCatalogRelease;
};

async function bytes(url: string, limit: number, signal: AbortSignal) {
  // Only the two fixed GitHub endpoints below are reachable. Do not forward a
  // Misty session, send the window URL, or follow a catalog-controlled redirect.
  const response = await fetch(url, {
    signal,
    redirect: "error",
    credentials: "omit",
    referrerPolicy: "no-referrer",
    cache: "no-store",
  });
  if (!response.ok || !response.body)
    throw Error("Couldn’t read the plugin catalog files from GitHub.");
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let length = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      length += value.length;
      if (length > limit) throw Error("The plugin download exceeds the size limit.");
      chunks.push(value);
    }
  } finally {
    await reader.cancel().catch(() => {});
  }
  const output = new Uint8Array(length);
  let offset = 0;
  for (const chunk of chunks) {
    output.set(chunk, offset);
    offset += chunk.length;
  }
  return output;
}

export function catalogEntries(document: unknown): CatalogListing[] {
  const parsed = pluginCatalogSchema.safeParse(document);
  if (!parsed.success || parsed.data.owner !== "stablyai")
    throw Error("The official catalog has an unsupported format.");
  return parsed.data.plugins.flatMap(({ id, description, source, releases }) => {
    const release = selectPluginCatalogRelease(releases, PLUGIN_SCHEMA_NEWEST_SINCE);
    // Limit remote installations to verified data packs. A catalog entry never
    // causes an executable, command, hook or CLI configuration to be installed.
    if (
      !release ||
      release.execution !== "data" ||
      !release.contributes?.length ||
      !release.contributes.every((item) =>
        [
          "themes",
          "terminalThemes",
          "newFiles",
          "syntaxes",
          "iconThemes",
          "fonts",
          "languagePacks",
        ].includes(item.kind),
      ) ||
      !id.startsWith("stablyai.") ||
      source.url !== OFFICIAL_MARKETPLACE_GIT_SOURCE.url ||
      !source.path?.startsWith("plugins/") ||
      !isPluginRepositoryPath(source.path)
    )
      return [];
    return [
      {
        key: "catalog." + id.slice("stablyai.".length),
        id,
        description,
        root: source.path,
        release,
      },
    ];
  });
}

export async function browseCatalog(signal: AbortSignal) {
  const listing = await bytes(raw + "main/orca-catalog.json", 4 * 1024 * 1024, signal);
  const entries = catalogEntries(JSON.parse(decode(listing)));
  if (!entries.length) throw Error("No compatible plugins found in the catalog.");
  return entries;
}

// Orca visits sorted directory entries depth first, comparing each segment in
// UTF-16 order. Sorting whole paths differs for e.g. "a.txt" and "a/b".
function treeOrder(left: string, right: string) {
  const a = left.split("/"),
    b = right.split("/");
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  }
  return a.length - b.length;
}

export async function treeDigest(files: ReadonlyMap<string, Uint8Array>) {
  const parts = [encoder.encode("orca-plugin-tree-v1\0")];
  for (const path of Array.from(files.keys()).sort(treeOrder)) {
    for (const value of [encoder.encode(path), files.get(path)!]) {
      const frame = new Uint8Array(8);
      new DataView(frame.buffer).setBigUint64(0, BigInt(value.length));
      parts.push(frame, new Uint8Array(value));
    }
  }
  const buffer = await new Blob(parts).arrayBuffer();
  const digest = await crypto.subtle.digest("SHA-256", buffer);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

export async function downloadRelease({ id, root, release }: CatalogListing, signal: AbortSignal) {
  if (
    !root.startsWith("plugins/") ||
    !isPluginRepositoryPath(root) ||
    !/^[a-f0-9]{40}$/.test(release.commit)
  )
    throw Error("Invalid plugin source.");
  const index = await bytes(
    "https://api.github.com/repos/" + repository + "/git/trees/" + release.commit + "?recursive=1",
    8 * 1024 * 1024,
    signal,
  );
  const { tree, truncated } = JSON.parse(decode(index));
  if (truncated || !Array.isArray(tree)) throw Error("GitHub returned an incomplete file list.");
  const wanted: { path: string; size: number; url: string }[] = [];
  const seen = new Set<string>();
  let total = 0;
  for (const item of tree) {
    if (typeof item?.path !== "string" || !item.path.startsWith(root + "/")) continue;
    const path = item.path.slice(root.length + 1);
    if (!isPluginRepositoryPath(path) || seen.has(path.toLowerCase()) || seen.size >= 2000)
      throw Error("Unsafe or duplicate file in the plugin.");
    seen.add(path.toLowerCase());
    if (item.type === "tree" && item.mode === "040000") continue;
    if (
      item.type !== "blob" ||
      !["100644", "100755"].includes(item.mode) ||
      !Number.isSafeInteger(item.size) ||
      item.size < 0 ||
      (total += item.size) > maxSize
    )
      throw Error("The plugin contains unsupported files or exceeds 50 MB.");
    wanted.push({
      path,
      size: item.size,
      url: raw + release.commit + "/" + item.path.split("/").map(encodeURIComponent).join("/"),
    });
  }
  const files = new Map<string, Uint8Array>();
  if (!wanted.some((item) => item.path === "orca-plugin.json"))
    throw Error("Missing plugin manifest.");
  async function next() {
    while (wanted.length) {
      const item = wanted.shift()!;
      const body = await bytes(item.url, item.size, signal);
      if (body.length !== item.size) throw Error("Incomplete plugin download.");
      files.set(item.path, body);
    }
  }
  await Promise.all(Array.from({ length: 4 }, () => next()));
  const contentHash = await treeDigest(files);
  if (contentHash !== release.contentHash)
    throw Error("The plugin files differ from the catalog release.");
  const result = await loadPluginFolder(
    Array.from(files, ([path, data]) => ({
      webkitRelativePath: "plugin/" + path,
      size: data.length,
      text: async () => decode(data),
      arrayBuffer: async () => new Uint8Array(data).buffer,
    })),
    { commit: release.commit, contentHash },
  );
  if (
    "stablyai." + result.manifest.id !== id ||
    result.profile !== "data" ||
    result.unsupported.length ||
    pluginCatalogReleaseError({
      release,
      manifest: result.manifest,
      resolvedCommit: release.commit,
      contentHash,
    })
  )
    throw Error("The plugin manifest does not match this supported release.");
  return result;
}
