import { invoke } from "@/shared/platform/native_invoke";
import type { Installation } from "./library";

export function extensionAppId(pluginId: string): string {
  const slug = pluginId
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return `ext-${slug || "plugin"}`;
}

export function extensionToolInternalName(pluginId: string, toolName: string): string {
  return `app.misty.ext.${pluginId}.${toolName}`;
}

function spaceIdFromScope(scope: string): string | null {
  if (!scope) return null;
  try {
    const parsed = JSON.parse(scope);
    if (!Array.isArray(parsed)) return null;
    const raw = parsed.length >= 4 ? parsed[3] : parsed.length === 3 ? parsed[2] : null;
    if (typeof raw !== "string") return null;
    const id = raw.trim();
    if (!id || id === "global" || id === "personal") return null;
    return id;
  } catch {
    return null;
  }
}

export function registerExtensionTools(
  installed: readonly Installation[],
  scope: string,
): () => void {
  const spaceId = spaceIdFromScope(scope);
  const registered: string[] = [];

  for (const row of installed) {
    if (!row.enabled || row.release.unsupported.length) continue;
    const { release } = row;
    const hasSdkCap = release.mistyCapabilities.includes("sdk:room");
    if (!hasSdkCap || !release.declaredTools.length) continue;

    const appId = extensionAppId(release.manifest.id);
    registered.push(appId);
    const tools = release.declaredTools.map((tool) => ({
      name: tool.name,
      description: tool.description || tool.summary || tool.name,
      inputSchema: tool.inputSchema ?? { type: "object", properties: {} },
      annotations: { readOnlyHint: tool.safety === "read" },
    }));
    void invoke("space_app_tools_standby", { appId, spaceId, tools }).catch(() => undefined);
  }

  return () => {
    for (const appId of registered) {
      void invoke("space_app_tools_withdraw", { appId }).catch(() => undefined);
    }
  };
}
