import { openExternalLink } from "@/shared/platform/open_external_link";
import { openFileTool } from "@/features/agents/tool_host";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import { notify } from "@misty/ui";

export function openTerminalPath(target: { path: string; isDir: boolean }): void {
  if (target.isDir) {
    void filesAPI
      .reveal(target.path)
      .catch(() => notify({ message: "Couldn't show that folder.", tone: "error" }));
    return;
  }
  openFileTool(target.path);
}

export function openTerminalUrl(url: string): void {
  void openExternalLink(url).catch(() =>
    notify({ message: "Couldn't open that link.", tone: "error" }),
  );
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
