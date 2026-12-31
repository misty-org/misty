import { openExternalLink } from "@/shared/platform/openExternalLink";
import { browserAvailable } from "@/shared/platform/os";
import { openLocalUrlInBrowser } from "@/features/browser";
import { openFileTool } from "@/features/agents/toolHost";
import { filesAPI } from "@/features/agents/context-panel/files/filesApi";
import { useSidePanel } from "@/features/agents/context-panel/sidePanelStore";
import { notify } from "@misty-ui/desktop";
import { isLocalServerUrl } from "./terminalPorts";

export function openTerminalPath(target: { path: string; isDir: boolean }): void {
  if (target.isDir) {
    void filesAPI
      .reveal(target.path)
      .catch(() => notify({ message: "Couldn't show that folder.", tone: "error" }));
    return;
  }
  openFileTool(target.path);
}

/** Opens an HTTP(S) URL directly in Misty's embedded Browser pane beside the chat. */
export function openTerminalUrlInBrowser(url: string): void {
  if (!browserAvailable()) {
    void openExternalLink(url).catch(() =>
      notify({ message: "Couldn't open that link.", tone: "error" }),
    );
    return;
  }
  const normalized = isLocalServerUrl(url) ?? url;
  openLocalUrlInBrowser(normalized);
  useSidePanel.getState().open("browser");
}

/**
 * Opens a terminal URL: local development servers open directly in Misty's embedded Browser tab
 * beside the chat unless `external` is requested; other links open in the system browser.
 */
export function openTerminalUrl(url: string, options?: { external?: boolean }): void {
  if (!options?.external && browserAvailable()) {
    const localUrl = isLocalServerUrl(url);
    if (localUrl) {
      openLocalUrlInBrowser(localUrl);
      useSidePanel.getState().open("browser");
      return;
    }
  }
  void openExternalLink(url).catch(() =>
    notify({ message: "Couldn't open that link.", tone: "error" }),
  );
}

export function resolveTerminalUrl(text: string): string | null {
  const value = text.trim().replace(/^['"(<]+|['")>,.;:!?]+$/g, "");
  if (!value || /\s/.test(value)) return null;
  if (/^https?:\/\//i.test(value)) {
    try {
      const parsed = new URL(value);
      if (parsed.username || parsed.password) return null;
      return parsed.href;
    } catch {
      return null;
    }
  }
  if (/^(?:localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0):\d{1,5}(?:[/?#].*)?$/i.test(value)) {
    return isLocalServerUrl(`http://${value}`);
  }
  return null;
}

export function resolveTerminalPath(text: string, cwd: string): string | null {
  if (!cwd) return null;
  const value = text.trim().replace(/^['"]|['"]$/g, "");
  if (!value || value.includes("\n") || /^[a-z][a-z0-9+.-]*:\/\//i.test(value)) return null;
  if (value.startsWith("/") || /^[A-Za-z]:[\\/]/.test(value)) return value;
  if (value.startsWith("~")) return null;
  const relative = value.replace(/^\.\//, "");
  if (!relative || relative.startsWith("../")) return null;
  return `${cwd.replace(/[\\/]+$/, "")}/${relative}`;
}
