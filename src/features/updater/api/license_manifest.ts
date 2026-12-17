// Adapted from T3 Code (3230a8a3). Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import {
  thirdPartyLicenseEntryKey,
  type ThirdPartyLicenseEntry,
  type ThirdPartyLicenseManifest,
} from "@misty/ui";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isStringArray(value: unknown): value is ReadonlyArray<string> {
  return Array.isArray(value) && value.every((entry) => typeof entry === "string");
}

function isHttpUrl(value: unknown): value is string {
  if (typeof value !== "string") return false;
  try {
    const url = new URL(value);
    return url.protocol === "https:" && !url.username && !url.password;
  } catch {
    return false;
  }
}

function decodeEntry(value: unknown): ThirdPartyLicenseEntry {
  if (!isRecord(value)) {
    throw new Error("Invalid bundled license entry.");
  }
  if (
    !isStringArray(value.bundles) ||
    value.bundles.length === 0 ||
    (value.kind !== "custom" && value.kind !== "package") ||
    typeof value.license !== "string" ||
    typeof value.name !== "string" ||
    typeof value.noticeText !== "string" ||
    (value.sourceUrl !== null && !isHttpUrl(value.sourceUrl)) ||
    (value.version !== null && typeof value.version !== "string")
  ) {
    throw new Error("Invalid bundled license entry.");
  }
  return {
    bundles: value.bundles,
    kind: value.kind,
    license: value.license,
    name: value.name,
    noticeText: value.noticeText,
    sourceUrl: value.sourceUrl,
    version: value.version,
  };
}

export function decodeThirdPartyLicenseManifest(value: unknown): ThirdPartyLicenseManifest {
  if (!isRecord(value) || value.schemaVersion !== 1 || !Array.isArray(value.entries)) {
    throw new Error("Unsupported license manifest.");
  }
  const entries = value.entries.map(decodeEntry);
  const entryKeys = new Set<string>();
  for (const entry of entries) {
    const key = thirdPartyLicenseEntryKey(entry);
    if (entryKeys.has(key)) {
      throw new Error("Duplicate bundled license entry.");
    }
    entryKeys.add(key);
  }
  return {
    schemaVersion: 1,
    entries,
  };
}

export async function loadLicenseManifest(signal: AbortSignal) {
  const response = await fetch("/third-party-licenses.json", {
    signal,
    credentials: "omit",
    redirect: "error",
  });
  if (!response.ok) throw new Error("The bundled licenses are unavailable.");
  return decodeThirdPartyLicenseManifest(await response.json());
}
