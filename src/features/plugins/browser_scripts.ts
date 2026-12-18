import { invoke } from "@/shared/platform/native_invoke";

export type SyncPageScriptInput = {
  id: string;
  matches: string[];
  runAt: "document_start" | "document_idle";
  code: string;
  css?: string;
};

function hasWhitespaceOrControl(value: string): boolean {
  if (/\s/.test(value)) return true;
  for (let i = 0; i < value.length; i++) {
    const code = value.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) return true;
  }
  return false;
}

export function isSafeBrowserMatchPattern(pattern: string): boolean {
  const trimmed = pattern.trim();
  if (!trimmed || hasWhitespaceOrControl(trimmed) || trimmed.toLowerCase() === "<all_urls>") {
    return false;
  }
  const idx = trimmed.indexOf("://");
  if (idx < 0) return false;
  const scheme = trimmed.slice(0, idx).toLowerCase();
  if (scheme !== "https" && scheme !== "http") return false;
  const rest = trimmed.slice(idx + 3);
  const slash = rest.indexOf("/");
  if (slash <= 0) return false;
  const hostPort = rest.slice(0, slash);
  if (hostPort.includes("@")) return false;
  const host = hostPort.split(":")[0].toLowerCase();
  if (!host || host === "*") return false;
  if (scheme === "http" && host !== "localhost" && host !== "127.0.0.1") return false;
  if (host.startsWith("*.")) {
    const suffix = host.slice(2);
    return suffix.includes(".") && !suffix.includes("*");
  }
  return !host.includes("*");
}

export async function syncExtensionPageScripts(
  installId: string,
  scripts: readonly SyncPageScriptInput[],
): Promise<void> {
  try {
    await invoke("ext_browser_scripts_sync", { installId, scripts: [...scripts] });
  } catch {
    // Non-Tauri test environments may not implement host IPC.
  }
}

export async function grantBrowserHost(installId: string, hostPattern: string): Promise<string[]> {
  try {
    return await invoke<string[]>("ext_browser_host_grant", { installId, hostPattern });
  } catch {
    return [];
  }
}

export async function revokeBrowserHost(
  installId: string,
  hostPattern?: string,
): Promise<string[]> {
  try {
    return await invoke<string[]>("ext_browser_host_revoke", {
      installId,
      hostPattern: hostPattern ?? null,
    });
  } catch {
    return [];
  }
}

export async function listBrowserHosts(installId: string): Promise<string[]> {
  try {
    return await invoke<string[]>("ext_browser_host_list", { installId });
  } catch {
    return [];
  }
}
