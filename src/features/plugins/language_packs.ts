import { useSyncExternalStore } from "react";
import type { PluginManifest } from "@plugin-protocol/plugins/manifest/plugin-manifest";
import type { ThemeFiles } from "./themes";

export const LANGUAGE_PACK_MAX_BYTES = 512 * 1024;
export const LANGUAGE_PACK_MAX_KEYS = 8000;

const FORBIDDEN_KEYS = new Set(["__proto__", "constructor", "prototype"]);

export type PluginLanguagePack = {
  pluginKey: string;
  locale: string;
  displayName: string;
  strings: Record<string, string>;
};

export function readLanguagePacks(
  manifest: PluginManifest,
  files: ThemeFiles,
  assets: ThemeFiles,
  pluginKey: string,
): { languagePacks: PluginLanguagePack[]; issues: string[] } {
  const languagePacks: PluginLanguagePack[] = [];
  const issues: string[] = [];

  for (const pack of manifest.contributes.languagePacks) {
    const raw = Object.hasOwn(files, pack.path) ? files[pack.path] : undefined;
    if (typeof raw !== "string") {
      issues.push(`Language pack ${pack.locale} needs ${pack.path}. Import the plugin folder.`);
      continue;
    }
    if (new TextEncoder().encode(raw).length > LANGUAGE_PACK_MAX_BYTES) {
      issues.push(`Language pack ${pack.locale} exceeds the 512 KB limit.`);
      continue;
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      issues.push(`Language pack ${pack.locale} (${pack.path}) is not valid JSON.`);
      continue;
    }
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      issues.push(`Language pack ${pack.locale} must be a JSON object of string translations.`);
      continue;
    }
    const entries = Object.entries(parsed as Record<string, unknown>);
    if (entries.length > LANGUAGE_PACK_MAX_KEYS) {
      issues.push(
        `Language pack ${pack.locale} exceeds ${LANGUAGE_PACK_MAX_KEYS} translation keys.`,
      );
      continue;
    }
    const strings: Record<string, string> = Object.create(null);
    let invalid = false;
    for (const [key, value] of entries) {
      if (FORBIDDEN_KEYS.has(key) || typeof value !== "string") {
        invalid = true;
        break;
      }
      strings[key] = value;
    }
    if (invalid) {
      issues.push(`Language pack ${pack.locale} contains unsafe keys or non-string values.`);
      continue;
    }
    assets[pack.path] = raw;
    languagePacks.push({
      pluginKey,
      locale: pack.locale,
      displayName: pack.displayName ?? `${pack.locale} — ${pluginKey}`,
      strings,
    });
  }

  return { languagePacks, issues };
}

let activePacks: readonly PluginLanguagePack[] = [];
const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

export function registerLanguagePacks(
  installed: readonly {
    enabled: boolean;
    release: { unsupported: readonly string[]; languagePacks: readonly PluginLanguagePack[] };
  }[],
): () => void {
  const next = installed.flatMap((row) =>
    row.enabled && !row.release.unsupported.length ? row.release.languagePacks : [],
  );
  activePacks = next;
  emit();
  return () => {
    if (activePacks === next) {
      activePacks = [];
      emit();
    }
  };
}

export function usePluginLanguagePacks(): readonly PluginLanguagePack[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => activePacks,
    () => activePacks,
  );
}

export function translatePluginString(locale: string, key: string, fallback: string): string {
  if (FORBIDDEN_KEYS.has(key)) return fallback;
  const normalized = locale.trim().toLowerCase();
  for (const pack of activePacks) {
    if (pack.locale.toLowerCase() !== normalized) continue;
    const hit = pack.strings[key];
    if (typeof hit === "string") return hit;
  }
  return fallback;
}
