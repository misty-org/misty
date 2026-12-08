// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { invoke } from "@/native/invoke";

export interface ChannelView {
  id: string;
  config: unknown;
  hasKey: boolean;
}

export interface EngineChannels {
  engine: string;
  channels: ChannelView[];
  current: string | null;
  enabled: boolean;
}

export interface OfficialConfigFile {
  path: string;
  format: "json" | "toml";
  content: string;
  exists: boolean;
}

export interface OfficialConfigDraft {
  path: string;
  content: string;
}

interface ProviderModelList {
  models: string[];
  endpoint: string;
}

export const channelsAPI = {
  list: () => invoke<EngineChannels[]>("engine_channels_list"),
  upsert: (engine: string, id: string, json: Record<string, unknown>) =>
    invoke<void>("engine_channels_upsert", { engine, id, json }),
  remove: (engine: string, id: string) => invoke<void>("engine_channels_delete", { engine, id }),
  setEnabled: (engine: string, enabled: boolean) =>
    invoke<void>("engine_channels_set_enabled", { engine, enabled }),
  setCurrent: (engine: string, id: string) =>
    invoke<void>("engine_channels_set_current", { engine, id }),
  reorder: (engine: string, ids: string[]) =>
    invoke<void>("engine_channels_reorder", { engine, ids }),
  models: (engine: string, args: { id?: string; baseUrl?: string; apiKey?: string }) =>
    invoke<ProviderModelList>("engine_channels_models", {
      engine,
      id: args.id ?? null,
      baseUrl: args.baseUrl ?? null,
      apiKey: args.apiKey ?? null,
    }),
  officialPaths: (engine: string) => invoke<string[]>("engine_channels_official_paths", { engine }),
  officialRead: (engine: string) =>
    invoke<OfficialConfigFile[]>("engine_channels_official_read", { engine }),
  officialWrite: (engine: string, files: OfficialConfigDraft[]) =>
    invoke<void>("engine_channels_official_write", { engine, files }),
};
