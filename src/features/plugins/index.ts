export { PluginsPage } from "./PluginsPage";
export { ExternalConnectorsSection } from "./ExternalConnectorsSection";
export { PluginCustomEditorView } from "./PluginCustomEditorView";
export { registerPluginWorkspaceBridge } from "./host_api";
export { InstalledPluginStatus, PluginRuntime } from "./PluginRuntime";
export { usePluginCustomEditor } from "./plugin_surfaces";

// Installation belongs to the local profile and Space. Contributions are
// registered with each viewing window independently and torn down on switch.
export function pluginScope(account: string, profile: string, space: string | null) {
  return account ? JSON.stringify([account, profile, space]) : "";
}
