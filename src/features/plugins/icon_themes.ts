// Adapted from Orca's plugin-icon-theme-registry.ts. MIT, see NOTICE.
import type { PluginIconThemeRegistration } from "@misty/ui";
import {
  isPlausiblePluginIconSvg,
  parsePluginIconThemeArtifact,
  pluginIconThemeIconRefs,
  PLUGIN_ICON_SVG_MAX_BYTES,
} from "@plugin-protocol/plugins/artifacts/plugin-icon-theme-artifact";

export const iconThemeLimit = 64 * 1024;
const maxIconBytes = 4 * 1024 * 1024;
export function iconTheme(text: string) {
  if (new TextEncoder().encode(text).length > iconThemeLimit)
    throw Error("The icon theme exceeds 64 KB.");
  const theme = parsePluginIconThemeArtifact(text, "strict");
  return { theme, paths: [...new Set(pluginIconThemeIconRefs(theme))] };
}

export function readIcons(
  path: string,
  files: Record<string, string>,
  assets: Record<string, string>,
): PluginIconThemeRegistration {
  function read(name: string) {
    const text = Object.hasOwn(files, name) ? files[name] : undefined;
    if (typeof text !== "string")
      throw Error("Import the plugin folder to include its icon files.");
    assets[name] = text;
    return text;
  }
  const { theme, paths } = iconTheme(read(path));
  let totalBytes = 0;
  const svgs = paths.map((path) => {
    const svg = read(path);
    const size = new TextEncoder().encode(svg).length;
    if (size > PLUGIN_ICON_SVG_MAX_BYTES || !isPlausiblePluginIconSvg(svg))
      throw Error("Icons must be SVG documents up to 64 KB.");
    totalBytes += size;
    if (totalBytes > maxIconBytes) throw Error("Icons exceed 4 MB in total.");
    return svg;
  });
  const byPath = new Map(paths.map((path, i) => [path, i]));
  const indexOf = (entries: Record<string, string>) =>
    Object.fromEntries(Object.entries(entries).map(([key, path]) => [key, byPath.get(path) ?? -1]));
  return {
    svgs,
    icons: indexOf(theme.icons),
    fileNames: indexOf(theme.fileNames),
    fileExtensions: indexOf(theme.fileExtensions),
    folderNames: indexOf(theme.folderNames),
    folderNamesExpanded: indexOf(theme.folderNamesExpanded),
  };
}
