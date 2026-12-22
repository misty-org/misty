import type { PluginCardEntry } from "@misty/ui";
import type { CatalogListing } from "./api/catalog";
import type { Installation } from "./library";
import type { Release } from "./manifest";
import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "./mcp_directory";
import { card, label } from "./plugin_labels";
import { hostPluginCard, providerSkillCard, remoteMcpCard } from "./unified_cards";
import type { useUnifiedExtensions } from "./use_unified_extensions";

export type PluginsPageMode = "all" | "discover" | "installed" | "mcp";

export function buildPluginCardEntries({
  catalog,
  records,
  remote,
  unified,
  mode,
}: {
  catalog: ReadonlyMap<string, Release>;
  records: ReadonlyMap<string, Installation>;
  remote: readonly CatalogListing[] | undefined;
  unified: ReturnType<typeof useUnifiedExtensions>;
  mode: PluginsPageMode;
}): PluginCardEntry[] {
  const cards = new Map<string, PluginCardEntry>(
    Array.from(catalog, ([key, release]) => [key, card(release, records.get(key))]),
  );
  for (const { key, release: listing, description, id, sourceId } of remote ?? []) {
    const row = records.get(key);
    cards.set(key, {
      id: key,
      name: listing.name ?? id,
      description,
      version: listing.version,
      source: sourceId === "community" ? "Community catalog" : "Orca catalog",
      enabled: row?.enabled,
      update: !!row && row.release.pin?.contentHash !== listing.contentHash,
      tags: [...new Set(listing.contributes?.map((item) => label(item.kind)))],
      preview: listing.themePreview,
    });
  }
  for (const plugin of unified.hostPlugins) {
    const entry = hostPluginCard(plugin);
    cards.set(entry.id, entry);
  }
  for (const skill of unified.providerSkills) {
    const entry = providerSkillCard(skill);
    cards.set(entry.id, entry);
  }
  for (const mcp of OFFICIAL_REMOTE_MCP_DIRECTORY) {
    const connection = unified.connectedApps.find((app) => app.url === mcp.url);
    const entry = remoteMcpCard(mcp, connection);
    cards.set(entry.id, entry);
  }
  return filterPluginEntries(Array.from(cards.values()), mode);
}

export function filterPluginEntries(
  entries: readonly PluginCardEntry[],
  mode: PluginsPageMode,
): PluginCardEntry[] {
  if (mode === "all") return [...entries];
  if (mode === "mcp") return entries.filter((entry) => entry.id.startsWith("mcp:"));
  const pluginOnly = entries.filter(
    (entry) => !entry.id.startsWith("skill:") && !entry.id.startsWith("mcp:"),
  );
  if (mode === "installed") {
    return pluginOnly.filter((entry) => entry.enabled !== undefined);
  }
  return pluginOnly;
}

export function catalogFilterForMode(mode: PluginsPageMode): "all" | "installed" | "available" {
  return mode === "installed" ? "installed" : "all";
}
