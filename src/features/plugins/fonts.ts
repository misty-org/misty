import { useSyncExternalStore } from "react";
import {
  PLUGIN_FONT_FILE_MAX_BYTES,
  PLUGIN_FONT_MIME,
  PLUGIN_FONTS_TOTAL_MAX_BYTES,
  pluginFontFamilyName,
  pluginFontFormat,
  type PluginFontFormat,
} from "@plugin-protocol/plugins/contributions/plugin-font-contribution";
import type { PluginManifest } from "@plugin-protocol/plugins/manifest/plugin-manifest";
import type { ThemeFiles } from "./themes";

export type PluginFontFace = {
  path: string;
  weight: string;
  style: "normal" | "italic";
  format: PluginFontFormat;
  dataUri: string;
};

export type PluginFontEntry = {
  pluginKey: string;
  family: string;
  cssFamily: string;
  faces: PluginFontFace[];
};

const DATA_URI_RE = /^data:(font\/woff2?);base64,([A-Za-z0-9+/=]+)$/;

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function base64ToBytes(encoded: string): Uint8Array | null {
  try {
    const binary = atob(encoded);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  } catch {
    return null;
  }
}

export function encodeFontDataUri(format: PluginFontFormat, bytes: Uint8Array): string {
  return `data:${PLUGIN_FONT_MIME[format]};base64,${bytesToBase64(bytes)}`;
}

function decodeFontDataUri(value: string): { format: PluginFontFormat; bytes: Uint8Array } | null {
  const match = DATA_URI_RE.exec(value);
  if (!match) return null;
  const format: PluginFontFormat = match[1] === "font/woff2" ? "woff2" : "woff";
  const bytes = base64ToBytes(match[2]);
  if (!bytes) return null;
  return { format, bytes };
}

export function readFonts(
  manifest: PluginManifest,
  files: ThemeFiles,
  assets: ThemeFiles,
  pluginKey: string,
): { fonts: PluginFontEntry[]; issues: string[] } {
  const fonts: PluginFontEntry[] = [];
  const issues: string[] = [];
  let totalBytes = 0;

  for (const contribution of manifest.contributes.fonts) {
    const faces: PluginFontFace[] = [];
    for (const face of contribution.faces) {
      const raw = Object.hasOwn(files, face.path) ? files[face.path] : undefined;
      if (typeof raw !== "string") {
        issues.push(
          `${contribution.family} needs font file ${face.path}. Import the plugin folder.`,
        );
        continue;
      }
      const decoded = decodeFontDataUri(raw);
      if (!decoded) {
        issues.push(`${contribution.family} font ${face.path} must be a valid WOFF or WOFF2 file.`);
        continue;
      }
      if (decoded.bytes.byteLength > PLUGIN_FONT_FILE_MAX_BYTES) {
        issues.push(`${contribution.family} font ${face.path} exceeds the 2 MB file limit.`);
        continue;
      }
      totalBytes += decoded.bytes.byteLength;
      if (totalBytes > PLUGIN_FONTS_TOTAL_MAX_BYTES) {
        issues.push("Plugin font files exceed the 8 MB total limit.");
        continue;
      }
      const verifiedFormat = pluginFontFormat(face.path, decoded.bytes);
      if (!verifiedFormat || verifiedFormat !== decoded.format) {
        issues.push(
          `${contribution.family} font ${face.path} has an invalid WOFF/WOFF2 signature.`,
        );
        continue;
      }
      assets[face.path] = raw;
      faces.push({
        path: face.path,
        weight: face.weight ?? "400",
        style: face.style ?? "normal",
        format: verifiedFormat,
        dataUri: raw,
      });
    }
    if (faces.length === contribution.faces.length) {
      fonts.push({
        pluginKey,
        family: contribution.family,
        cssFamily: pluginFontFamilyName(pluginKey, contribution.family),
        faces,
      });
    }
  }

  return { fonts, issues };
}

let activeFonts: readonly PluginFontEntry[] = [];
const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

function syncFontStyleElement(entries: readonly PluginFontEntry[]) {
  if (typeof document === "undefined") return;
  const existing = document.querySelector<HTMLStyleElement>("style[data-misty-plugin-fonts]");
  if (!entries.length) {
    existing?.remove();
    return;
  }
  const css = entries
    .flatMap((entry) =>
      entry.faces.map(
        (face) =>
          `@font-face { font-family: ${JSON.stringify(entry.cssFamily)}; src: url("${face.dataUri}") format("${face.format}"); font-weight: ${face.weight}; font-style: ${face.style}; font-display: swap; }`,
      ),
    )
    .join("\n");
  const el = existing ?? document.createElement("style");
  el.dataset.mistyPluginFonts = "true";
  el.textContent = css;
  if (!existing) document.head.appendChild(el);
}

export function registerPluginFonts(
  installed: readonly {
    enabled: boolean;
    release: { unsupported: readonly string[]; fonts: readonly PluginFontEntry[] };
  }[],
): () => void {
  const next = installed.flatMap((row) =>
    row.enabled && !row.release.unsupported.length ? row.release.fonts : [],
  );
  activeFonts = next;
  syncFontStyleElement(next);
  emit();
  return () => {
    if (activeFonts === next) {
      activeFonts = [];
      syncFontStyleElement([]);
      emit();
    }
  };
}

export function usePluginFonts(): readonly PluginFontEntry[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => activeFonts,
    () => activeFonts,
  );
}
