import { invoke } from "@/native/invoke";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export interface ScriptTrustRecord {
  file: string;
  sha256: string;
  trustedAt: number;
}

type ScriptTrustMap = Record<string, ScriptTrustRecord>;

function normalizePath(raw: string): string {
  const trimmed = raw.trim();
  return trimmed.length > 1 ? trimmed.replace(/[\\/]+$/, "") : trimmed;
}

function normalizeMap(raw: unknown): ScriptTrustMap | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const out: ScriptTrustMap = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!value || typeof value !== "object") continue;
    const item = value as Partial<ScriptTrustRecord>;
    if (
      typeof item.file !== "string" ||
      !item.file.trim() ||
      typeof item.sha256 !== "string" ||
      !/^[a-f0-9]{64}$/i.test(item.sha256)
    ) {
      continue;
    }
    const path = normalizePath(key);
    if (!path) continue;
    out[path] = {
      file: item.file.trim(),
      sha256: item.sha256.toLowerCase(),
      trustedAt:
        typeof item.trustedAt === "number" && Number.isFinite(item.trustedAt) && item.trustedAt > 0
          ? item.trustedAt
          : 0,
    };
  }
  return out;
}

const storage = createDeviceSettingMap<ScriptTrustMap>({
  scope: "shell.script-trust.v1",
  normalize: normalizeMap,
});

export function isScriptConfigTrusted(
  scope: string,
  repoPath: string,
  file: string,
  sha256: string,
): boolean {
  const path = normalizePath(repoPath);
  const record = storage.get(scope)?.[path];
  if (!record) return false;
  return record.file === file.trim() && record.sha256 === sha256.toLowerCase();
}

export async function trustScriptConfig(
  scope: string,
  repoPath: string,
  file: string,
  sha256: string,
): Promise<void> {
  const path = normalizePath(repoPath);
  if (!path || !file.trim() || !/^[a-f0-9]{64}$/i.test(sha256)) return;
  const trimmedFile = file.trim();
  const normalizedSha = sha256.toLowerCase();
  const allow = () =>
    invoke("project_misty_json_trust", { folder: path, file: trimmedFile, sha256: normalizedSha });
  // Another computer has to have heard of it before this one stops asking.
  const elsewhere = parseRemoteFolder(path);
  if (elsewhere) await allow();
  storage.set(scope, (prev) => ({
    ...(prev ?? {}),
    [path]: {
      file: trimmedFile,
      sha256: normalizedSha,
      trustedAt: Date.now(),
    },
  }));
  if (!elsewhere && hasTauriInternals()) await allow().catch(() => {});
}
