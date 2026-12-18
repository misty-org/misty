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
import {
  findKilledPlugin,
  isPluginKillListTooFarInFuture,
  pluginKillListSchema,
  type PluginKillList,
  type PluginKillListEntry,
} from "@plugin-protocol/plugins/catalog/plugin-kill-list";
import {
  isReservedPluginIdentity,
  OFFICIAL_MARKETPLACE_GIT_SOURCE,
} from "@plugin-protocol/plugins/catalog/plugin-marketplace";
import { PLUGIN_SCHEMA_NEWEST_SINCE } from "@plugin-protocol/plugins/installation/plugin-host-version";
import { isPluginRepositoryPath } from "@plugin-protocol/plugins/installation/plugin-path-safety";
import { loadPluginFolder } from "@/features/plugins/folder";

export type CatalogSourceId = "official" | "community";

export const CATALOG_SOURCES: Readonly<
  Record<
    CatalogSourceId,
    { id: CatalogSourceId; label: string; owner: string; repository: string; gitUrl: string }
  >
> = {
  official: {
    id: "official",
    label: "Official Orca catalog",
    owner: "stablyai",
    repository: "stablyai/orca-plugins",
    gitUrl: OFFICIAL_MARKETPLACE_GIT_SOURCE.url,
  },
  community: {
    id: "community",
    label: "Orca community catalog",
    owner: "stablyai",
    repository: "stablyai/orca-community-plugins",
    gitUrl: "https://github.com/stablyai/orca-community-plugins.git",
  },
};

export const PLUGIN_KILL_LIST_URL = "https://orca.dev/plugins/kill-list.json";

const DATA_PACK_CONTRIBUTION_KINDS = new Set([
  "themes",
  "terminalThemes",
  "newFiles",
  "syntaxes",
  "iconThemes",
  "fonts",
  "languagePacks",
]);

const ALLOWED_REPOSITORIES = new Set<string>([
  CATALOG_SOURCES.official.repository,
  CATALOG_SOURCES.community.repository,
]);

const maxSize = 50 * 1024 * 1024;
const encoder = new TextEncoder();
const decode = (bytes: Uint8Array) => new TextDecoder("utf-8", { fatal: true }).decode(bytes);

export type CatalogListing = {
  key: string;
  id: string;
  description?: string;
  root: string;
  release: PluginCatalogRelease;
  sourceId?: CatalogSourceId;
  repository?: string;
  requiresConsent?: boolean;
  elevatedTrust?: boolean;
};

export type CatalogBrowseOptions = {
  source?: CatalogSourceId;
  includeExecutables?: boolean;
  allowCommunity?: boolean;
  killList?: PluginKillList | null;
};

export type CatalogDownloadOptions = {
  killList?: PluginKillList | null;
  allowExecutables?: boolean;
  allowCommunity?: boolean;
};

async function bytes(url: string, limit: number, signal: AbortSignal) {
  // Only the fixed GitHub / kill-list endpoints below are reachable. Do not forward a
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

export async function fetchKillList(signal: AbortSignal): Promise<PluginKillList> {
  const rawBytes = await bytes(PLUGIN_KILL_LIST_URL, 2 * 1024 * 1024, signal);
  const parsed = pluginKillListSchema.safeParse(JSON.parse(decode(rawBytes)));
  if (!parsed.success) throw Error("The plugin kill-list has an unsupported format.");
  if (isPluginKillListTooFarInFuture(parsed.data)) {
    throw Error("The plugin kill-list timestamp is too far in the future.");
  }
  return parsed.data;
}

export function isListingKilled(
  killList: PluginKillList | null | undefined,
  id: string,
): PluginKillListEntry | null {
  return killList ? findKilledPlugin(killList, id) : null;
}

export function catalogEntries(
  document: unknown,
  options: CatalogBrowseOptions = {},
): CatalogListing[] {
  const sourceId: CatalogSourceId = options.source ?? "official";
  if (sourceId === "community" && !options.allowCommunity) return [];
  const cfg = CATALOG_SOURCES[sourceId];
  const parsed = pluginCatalogSchema.safeParse(document);
  if (!parsed.success || parsed.data.owner !== cfg.owner)
    throw Error("The official catalog has an unsupported format.");

  return parsed.data.plugins.flatMap<CatalogListing>(({ id, description, source, releases }) => {
    if (options.killList && findKilledPlugin(options.killList, id)) return [];
    const release = selectPluginCatalogRelease(releases, PLUGIN_SCHEMA_NEWEST_SINCE);
    if (!release || !release.contributes?.length) return [];
    if (
      source.url !== cfg.gitUrl ||
      !source.path?.startsWith("plugins/") ||
      !isPluginRepositoryPath(source.path)
    ) {
      return [];
    }

    const isDataPack =
      release.execution === "data" &&
      release.contributes.every((item) => DATA_PACK_CONTRIBUTION_KINDS.has(item.kind));

    if (sourceId === "official") {
      if (!id.startsWith("stablyai.")) return [];
      if (!isDataPack && !options.includeExecutables) return [];
      const requiresConsent = !isDataPack;
      const elevatedTrust = release.execution === "trusted-worker";
      return [
        {
          key: "catalog." + id.slice("stablyai.".length),
          id,
          description,
          root: source.path,
          release,
          sourceId: "official",
          repository: cfg.repository,
          requiresConsent,
          elevatedTrust,
        },
      ];
    }

    // Community catalog: reject reserved official publisher/prefix impersonation.
    const dot = id.indexOf(".");
    if (dot <= 0 || dot >= id.length - 1) return [];
    const publisher = id.slice(0, dot);
    const pluginId = id.slice(dot + 1);
    if (publisher === "stablyai" || isReservedPluginIdentity(id)) {
      return [];
    }
    if (!isDataPack && !options.includeExecutables) return [];
    return [
      {
        key: "community." + id,
        id,
        description,
        root: source.path,
        release,
        sourceId: "community",
        repository: cfg.repository,
        requiresConsent: true,
        elevatedTrust: release.execution === "trusted-worker",
      },
    ];
  });
}

export async function browseCatalog(
  signal: AbortSignal,
  options: CatalogBrowseOptions = {},
): Promise<CatalogListing[]> {
  const sourceId: CatalogSourceId = options.source ?? "official";
  const cfg = CATALOG_SOURCES[sourceId];
  const rawBase = "https://raw.githubusercontent.com/" + cfg.repository + "/";
  const listing = await bytes(rawBase + "main/orca-catalog.json", 4 * 1024 * 1024, signal);
  const entries = catalogEntries(JSON.parse(decode(listing)), options);
  if (!entries.length && sourceId === "official") {
    throw Error("No compatible plugins found in the catalog.");
  }
  return entries;
}

export async function browseEnabledCatalogs(
  signal: AbortSignal,
  opts: {
    includeOfficialExecutables: boolean;
    includeCommunity: boolean;
    killList?: PluginKillList | null;
  },
): Promise<CatalogListing[]> {
  const official = await browseCatalog(signal, {
    source: "official",
    includeExecutables: opts.includeOfficialExecutables,
    killList: opts.killList,
  });
  if (!opts.includeCommunity) return official;
  const community = await browseCatalog(signal, {
    source: "community",
    allowCommunity: true,
    includeExecutables: opts.includeOfficialExecutables,
    killList: opts.killList,
  }).catch(() => [] as CatalogListing[]);
  const seen = new Set(official.map((item) => item.key));
  return [...official, ...community.filter((item) => !seen.has(item.key))];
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

export async function downloadRelease(
  listing: CatalogListing,
  signal: AbortSignal,
  options: CatalogDownloadOptions = {},
) {
  const { id, root, release } = listing;
  const sourceId: CatalogSourceId = listing.sourceId ?? "official";
  const repo = listing.repository ?? CATALOG_SOURCES[sourceId].repository;
  if (!ALLOWED_REPOSITORIES.has(repo)) throw Error("Invalid plugin source.");
  if (sourceId === "community" && !options.allowCommunity) {
    throw Error("Enable the community catalog before installing community plugins.");
  }
  const killed = isListingKilled(options.killList, id);
  if (killed) {
    throw Error(`This plugin has been revoked: ${killed.reason}`);
  }
  if (
    !root.startsWith("plugins/") ||
    !isPluginRepositoryPath(root) ||
    !/^[a-f0-9]{40}$/.test(release.commit)
  )
    throw Error("Invalid plugin source.");

  const rawBase = "https://raw.githubusercontent.com/" + repo + "/";
  const index = await bytes(
    "https://api.github.com/repos/" + repo + "/git/trees/" + release.commit + "?recursive=1",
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
      url: rawBase + release.commit + "/" + item.path.split("/").map(encodeURIComponent).join("/"),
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
  const expectedIdMatches =
    sourceId === "official"
      ? "stablyai." + result.manifest.id === id
      : id.endsWith("." + result.manifest.id);
  const profileAllowed = result.profile === "data" || Boolean(options.allowExecutables);
  if (
    !expectedIdMatches ||
    !profileAllowed ||
    result.unsupported.length ||
    pluginCatalogReleaseError({
      release,
      manifest: result.manifest,
      resolvedCommit: release.commit,
      contentHash,
    })
  )
    throw Error("The plugin manifest does not match this supported release.");
  return sourceId === "community" ? { ...result, key: listing.key } : result;
}
