import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { invoke } from "@/shared/platform/native_invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

export const listingKinds = ["mcps"] as const;
export type ListingKind = (typeof listingKinds)[number];

export interface RegistryCategory {
  id: string;
  name: string;
}

export interface RegistryPick {
  id: string;
  title: string;
  detail?: string;
  apps: string[];
}

export interface ShardRef {
  path: string;
  sha256: string;
  size: number;
}

export interface Listing {
  count: number;
  top: ShardRef;
  categories: Record<string, ShardRef & { count: number }>;
}

export interface ListingEntry {
  id: string;
  name: string;
  description: string;
  maker: string;
  category: string;
  rank?: number;
  avatar?: string;
}

export interface McpEnv {
  name: string;
  secret: boolean;
  required: boolean;
}

export interface McpEntry extends ListingEntry {
  homepage?: string;
  remote?: { url: string };
  package?: { type: string; identifier: string; version: string; args?: string[] };
  env?: McpEnv[];
  registry?: { name: string };
}

export type EntryOf<K extends ListingKind> = K extends "mcps" ? McpEntry : ListingEntry;

interface RegistryDocument {
  categories: RegistryCategory[];
  picks: RegistryPick[] | null;
  apps: unknown[];
  engines: unknown[];
  listings: Partial<Record<ListingKind, Listing>>;
  published_at: string;
}

const first: RegistryDocument = {
  categories: [],
  picks: [],
  apps: [],
  engines: [],
  listings: {},
  published_at: "",
};

export const useRegistry = create<RegistryDocument>(() => first);

async function load() {
  try {
    useRegistry.setState(await invoke<RegistryDocument>("registry_get"));
  } catch {}
}

let followed: Promise<void> | undefined;

export function followRegistry(): Promise<void> {
  if (followed) return followed;
  if (!hasTauriInternals()) return Promise.resolve();
  followed = load();
  void listen("misty://registry-changed", () => void load());
  return followed;
}

export async function refreshRegistry(): Promise<void> {
  await invoke<string>("registry_refresh");
  await load();
}

export interface KeyedLaunch {
  command: string;
  args: string[];
}

export const registryInstalls = {
  mcpKeys: (server: string, values: [string, string][]) =>
    invoke<KeyedLaunch | null>("registry_mcp_keys", { server, values }),
};

export const registryShards = {
  find: <K extends ListingKind>(kind: K, ids: string[]) =>
    invoke<EntryOf<K>[]>("registry_find", { kind, ids }),
};
