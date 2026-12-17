import { useCallback, useEffect, useState } from "react";
import { invoke } from "@/shared/platform/native_invoke";
import { openExternalLink } from "@/shared/platform/open_external_link";
import type { RemoteMcpDirectoryEntry } from "./mcp_directory";

export type HostPluginInfo = {
  name: string;
  version: string;
  description: string;
  entry: string;
  permissions: string[];
  enabled: boolean;
  path: string;
  source: string;
  runtime?: string | null;
  hooks: string[];
  commands: string[];
  keybindings: string[];
  running: boolean;
};

export type DiscoveredProviderSkill = {
  id: string;
  name: string;
  description: string;
  scope: string;
  path: string;
  provider: string;
};

export type DirectAppConnection = {
  id: string;
  app: string;
  name: string;
  url: string;
  created_at: string;
};

const SKILL_PROVIDERS = ["claude", "codex", "gemini", "grok", "agy"] as const;

export function useUnifiedExtensions(scope: string) {
  const [hostPlugins, setHostPlugins] = useState<HostPluginInfo[]>([]);
  const [providerSkills, setProviderSkills] = useState<DiscoveredProviderSkill[]>([]);
  const [connectedApps, setConnectedApps] = useState<DirectAppConnection[]>([]);

  const refresh = useCallback(async () => {
    if (!scope) {
      setHostPlugins([]);
      setProviderSkills([]);
      setConnectedApps([]);
      return;
    }

    const [pluginsResult, appsResult, skillsPerProvider] = await Promise.all([
      invoke<HostPluginInfo[]>("host_plugins_list", {}).catch(() => null),
      invoke<DirectAppConnection[]>("direct_apps_list", {}).catch(() => null),
      Promise.all(
        SKILL_PROVIDERS.map((engine) =>
          invoke<Omit<DiscoveredProviderSkill, "provider">[]>("skills_discover", { engine })
            .then((rows) =>
              Array.isArray(rows) ? rows.map((row) => ({ ...row, provider: engine })) : [],
            )
            .catch(() => [] as DiscoveredProviderSkill[]),
        ),
      ),
    ]);

    if (Array.isArray(pluginsResult)) setHostPlugins(pluginsResult);
    if (Array.isArray(appsResult)) setConnectedApps(appsResult);

    const seen = new Set<string>();
    const deduped: DiscoveredProviderSkill[] = [];
    for (const group of skillsPerProvider) {
      for (const skill of group) {
        const key = `${skill.provider}:${skill.id}:${skill.path}`;
        if (seen.has(key)) continue;
        seen.add(key);
        deduped.push(skill);
      }
    }
    setProviderSkills(deduped);
  }, [scope]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const toggleHostPlugin = useCallback(async (name: string, enabled: boolean) => {
    const updated = await invoke<HostPluginInfo[]>("host_plugin_toggle", { name, enabled });
    if (Array.isArray(updated)) setHostPlugins(updated);
  }, []);

  const installHostPlugin = useCallback(async (source: string, name?: string) => {
    const updated = await invoke<HostPluginInfo[]>("host_plugin_install", {
      source: source.trim(),
      ...(name?.trim() ? { name: name.trim() } : {}),
    });
    if (Array.isArray(updated)) setHostPlugins(updated);
  }, []);

  const uninstallHostPlugin = useCallback(async (name: string) => {
    const updated = await invoke<HostPluginInfo[]>("host_plugin_uninstall", { name });
    if (Array.isArray(updated)) setHostPlugins(updated);
  }, []);

  const connectRemoteMcp = useCallback(
    async (entry: RemoteMcpDirectoryEntry) => {
      const started = await invoke<{ url?: string }>("direct_apps_connect", {
        name: entry.name,
        url: entry.url,
      });
      if (started?.url) {
        await openExternalLink(started.url);
      }
      const apps = await invoke<DirectAppConnection[]>("direct_apps_list", {}).catch(() => null);
      if (Array.isArray(apps)) setConnectedApps(apps);
    },
    [],
  );

  const disconnectRemoteMcp = useCallback(async (id: string) => {
    await invoke<void>("direct_apps_disconnect", { id });
    const apps = await invoke<DirectAppConnection[]>("direct_apps_list", {}).catch(() => null);
    if (Array.isArray(apps)) setConnectedApps(apps);
  }, []);

  return {
    hostPlugins,
    providerSkills,
    connectedApps,
    refresh,
    toggleHostPlugin,
    installHostPlugin,
    uninstallHostPlugin,
    connectRemoteMcp,
    disconnectRemoteMcp,
  };
}
