import { PLUGIN_ICON_SVG_MAX_BYTES } from "@plugin-protocol/plugins/artifacts/plugin-icon-theme-artifact";
import { iconTheme, iconThemeLimit } from "./icon_themes";
import {
  PLUGIN_SYNTAX_CONFIGURATION_MAX_BYTES,
  PLUGIN_SYNTAX_GRAMMAR_MAX_BYTES,
} from "@plugin-protocol/plugins/artifacts/plugin-syntax-artifact";
import {
  PLUGIN_FONT_FILE_MAX_BYTES,
  PLUGIN_FONTS_TOTAL_MAX_BYTES,
  pluginFontFormat,
} from "@plugin-protocol/plugins/contributions/plugin-font-contribution";
import { PLUGIN_NEW_FILE_TEMPLATE_MAX_BYTES } from "@plugin-protocol/plugins/contributions/plugin-new-file-contribution";
import { PLUGIN_MANIFEST_FILENAME } from "@plugin-protocol/plugins/manifest/plugin-manifest";
import { encodeFontDataUri } from "./fonts";
import { LANGUAGE_PACK_MAX_BYTES } from "./language_packs";
import { inspect, maxManifestBytes, type CatalogPin } from "./manifest";
import { MISTY_MANIFEST_FILENAME } from "./misty_manifest";
import { SKILL_MD_MAX_BYTES } from "./skills";
import { themeLimit, type ThemeFiles } from "./themes";

// Read only declared artifacts from the directory selected by the user.
// No native path resolution or access to neighboring files.
type Entry = Pick<File, "size" | "webkitRelativePath" | "text" | "arrayBuffer">;
export async function loadPluginFolder(files: readonly Entry[], pin?: CatalogPin) {
  const entries = new Map<string, Entry>();
  let root: string | undefined;
  for (const file of files) {
    const parts = file.webkitRelativePath.split("/");
    const directory = parts.shift();
    if (
      !directory ||
      !parts.length ||
      parts.some((p) => !p || p === "." || p === "..") ||
      (root && root !== directory)
    )
      throw new Error("Select one plugin folder.");
    root = directory;
    const path = parts.join("/");
    if (entries.has(path)) throw new Error("Duplicate file in plugin folder.");
    entries.set(path, file);
  }
  const manifest =
    entries.get(MISTY_MANIFEST_FILENAME) ??
    entries.get(PLUGIN_MANIFEST_FILENAME) ??
    entries.get("misty-plugin.json");
  if (!manifest)
    throw new Error(
      "Choose the folder containing misty-extension.json, misty-plugin.json, or orca-plugin.json.",
    );
  if (manifest.size > maxManifestBytes) throw new Error("The manifest exceeds 128 KB.");
  const text = await manifest.text();
  const inspected = inspect(text);
  const m = inspected.manifest;
  const assets: ThemeFiles = Object.create(null);
  for (const { path } of [...m.contributes.themes, ...m.contributes.terminalThemes]) {
    const file = entries.get(path.replaceAll("\\", "/"));
    if (!file) throw new Error(`Missing theme file ${path}.`);
    if (file.size > themeLimit) throw new Error("Theme files cannot exceed 16 KB.");
    assets[path] = await file.text();
  }
  async function readText(path: string, limit: number, kind: string) {
    const file = entries.get(path.replaceAll("\\", "/"));
    if (!file) throw new Error("Missing " + kind + " file " + path + ".");
    if (file.size > limit) throw new Error(kind + " files cannot exceed " + limit / 1024 + " KB.");
    const data = await file.arrayBuffer();
    try {
      assets[path] = new TextDecoder("utf-8", { fatal: true }).decode(data);
    } catch {
      throw new Error(kind + " files must be UTF-8 text.");
    }
  }
  for (const { path } of m.contributes.iconThemes) {
    await readText(path, iconThemeLimit, "icon theme");
    const { paths } = iconTheme(assets[path]);
    let remaining = 4 * 1024 * 1024;
    for (const svg of paths) {
      await readText(svg, PLUGIN_ICON_SVG_MAX_BYTES, "icon");
      remaining -= new TextEncoder().encode(assets[svg]).length;
      if (remaining < 0) throw Error("Icons exceed 4 MB in total.");
    }
  }
  for (const { template } of m.contributes.newFiles) {
    if (template !== undefined)
      await readText(template, PLUGIN_NEW_FILE_TEMPLATE_MAX_BYTES, "template");
  }
  for (const { path, configuration } of m.contributes.syntaxes) {
    await readText(path, PLUGIN_SYNTAX_GRAMMAR_MAX_BYTES, "grammar");
    if (configuration)
      await readText(configuration, PLUGIN_SYNTAX_CONFIGURATION_MAX_BYTES, "configuration");
  }
  let fontTotalBytes = 0;
  for (const font of m.contributes.fonts) {
    for (const face of font.faces) {
      const file = entries.get(face.path.replaceAll("\\", "/"));
      if (!file) throw new Error(`Missing font file ${face.path}.`);
      if (file.size > PLUGIN_FONT_FILE_MAX_BYTES)
        throw new Error("Font files cannot exceed 2 MB.");
      fontTotalBytes += file.size;
      if (fontTotalBytes > PLUGIN_FONTS_TOTAL_MAX_BYTES)
        throw new Error("Font files exceed 8 MB in total.");
      const bytes = new Uint8Array(await file.arrayBuffer());
      const format = pluginFontFormat(face.path, bytes);
      if (!format) throw new Error(`Invalid WOFF/WOFF2 font file ${face.path}.`);
      assets[face.path] = encodeFontDataUri(format, bytes);
    }
  }
  for (const { path } of m.contributes.languagePacks) {
    await readText(path, LANGUAGE_PACK_MAX_BYTES, "language pack");
  }
  for (const { path } of inspected.declaredSkills) {
    await readText(path, SKILL_MD_MAX_BYTES, "skill");
  }
  const workerEntry = inspected.workerSpec?.entry ?? (inspected.profile === "trusted-worker" ? m.main : undefined);
  if (workerEntry) {
    const file = entries.get(workerEntry.replaceAll("\\", "/"));
    if (!file) throw new Error(`Missing worker file ${workerEntry}.`);
    if (workerEntry.toLowerCase().endsWith(".wasm")) {
      const MAX_WASM_BYTES = 16 * 1024 * 1024;
      if (file.size > MAX_WASM_BYTES) throw new Error("Wasm worker files cannot exceed 16 MB.");
      const bytes = new Uint8Array(await file.arrayBuffer());
      let binary = "";
      for (let i = 0; i < bytes.length; i += 0x8000) {
        binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      }
      assets[workerEntry] = `data:application/wasm;base64,${btoa(binary)}`;
    } else {
      await readText(workerEntry, 2 * 1024 * 1024, "worker");
    }
  }
  for (const connector of inspected.connectors) {
    await readText(connector.openapi, 2 * 1024 * 1024, "connector OpenAPI");
  }
  for (const { path } of m.contributes.vmRecipes) {
    await readText(path, 128 * 1024, "environment recipe");
  }
  for (const ps of inspected.pageScripts) {
    await readText(ps.entry, 256 * 1024, "page script");
    if (ps.css) await readText(ps.css, 256 * 1024, "page script CSS");
  }
  for (const action of inspected.browserActions) {
    await readText(action.popup, 2 * 1024 * 1024, "browser action popup");
  }
  const hasUiSurfaces =
    m.contributes.panels.length > 0 ||
    m.contributes.customEditors.length > 0 ||
    inspected.browserActions.length > 0;
  if (hasUiSurfaces) {
    const MAX_UI_FILE = 2 * 1024 * 1024;
    const MAX_UI_TOTAL = 16 * 1024 * 1024;
    let totalUiBytes = 0;
    for (const surface of [...m.contributes.panels, ...m.contributes.customEditors]) {
      await readText(surface.entry, MAX_UI_FILE, "panel");
      totalUiBytes += new TextEncoder().encode(assets[surface.entry]).length;
    }
    const textAssetExts = [".html", ".htm", ".js", ".mjs", ".css", ".json", ".svg"];
    const binaryAssetMimes: Record<string, string> = {
      ".png": "image/png",
      ".jpg": "image/jpeg",
      ".jpeg": "image/jpeg",
      ".webp": "image/webp",
      ".gif": "image/gif",
      ".woff": "font/woff",
      ".woff2": "font/woff2",
    };
    for (const [path, file] of entries) {
      if (
        Object.hasOwn(assets, path) ||
        path === MISTY_MANIFEST_FILENAME ||
        path === PLUGIN_MANIFEST_FILENAME ||
        path === "misty-plugin.json"
      )
        continue;
      const lower = path.toLowerCase();
      const isText = textAssetExts.some((ext) => lower.endsWith(ext));
      const binaryExt = Object.keys(binaryAssetMimes).find((ext) => lower.endsWith(ext));
      if (!isText && !binaryExt) continue;
      if (file.size > MAX_UI_FILE) throw new Error("Plugin UI asset exceeds 2 MB.");
      totalUiBytes += file.size;
      if (totalUiBytes > MAX_UI_TOTAL) throw new Error("Plugin UI assets exceed 16 MB.");
      if (isText) {
        await readText(path, MAX_UI_FILE, "asset");
      } else if (binaryExt) {
        const bytes = new Uint8Array(await file.arrayBuffer());
        let binary = "";
        for (let i = 0; i < bytes.length; i += 0x8000) {
          binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
        }
        assets[path] = `data:${binaryAssetMimes[binaryExt]};base64,${btoa(binary)}`;
      }
    }
  }
  return inspect(text, pin ? "catalog" : "file", assets, pin);
}
