export { usePluginNewFiles } from "./PluginNewFiles";
export { PluginsPage } from "./PluginsPage";
export { PluginPanelHost } from "./PluginPanelHost";
export { PluginCustomEditorView } from "./PluginCustomEditorView";
export { usePluginStatusBarStore, type PluginStatusBarItem } from "./host_api";
export { InstalledPluginStatus, PluginRuntime } from "./PluginRuntime";
export {
  usePluginPanels,
  usePluginCustomEditors,
  usePluginCustomEditor,
  findPluginCustomEditor,
  usePluginTools,
  type PluginPanelEntry,
  type PluginCustomEditorEntry,
} from "./plugin_surfaces";
export { usePluginFonts, type PluginFontEntry } from "./fonts";
export {
  usePluginLanguagePacks,
  translatePluginString,
  type PluginLanguagePack,
} from "./language_packs";
export {
  OFFICIAL_REMOTE_MCP_DIRECTORY,
  ORCA_PARITY_OAUTH_PROVIDERS,
  type RemoteMcpDirectoryEntry,
  type OrcaParityOAuthProvider,
} from "./mcp_directory";

// Installation belongs to the local profile and Space. Contributions are
// registered with each viewing window independently and torn down on switch.
export function pluginScope(account: string, profile: string, space: string | null) {
  return account ? JSON.stringify([account, profile, space]) : "";
}
