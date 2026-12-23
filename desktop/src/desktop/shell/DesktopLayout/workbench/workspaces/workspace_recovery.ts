import type { EditorOwner } from "./files/workspace_drafts";

// Recovery keys partition metadata by account, profile, window, Space, workspace,
// bound folder and view. The hashes are lookup keys, never access grants.
export async function digest(value: string) {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
  return Array.from(new Uint8Array(bytes), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export async function scopeKeys(owner: EditorOwner) {
  try {
    const { account, root, scope, workspaceId, viewId } = owner;
    const route: unknown = JSON.parse(scope);
    if (
      !account ||
      !workspaceId ||
      !viewId ||
      !Array.isArray(route) ||
      route.length !== 4 ||
      route[0] !== account ||
      ![route[1], route[2], ...(route[3] === null ? [] : [route[3]])].every(
        (id) => typeof id === "string" && id,
      )
    )
      return;
    if (
      !/^(?:\/|[a-zA-Z]:[\\/]|\\\\)/.test(root) ||
      root.includes("\0") ||
      root.split(/[\\/]/).includes("..")
    )
      return;
    const [workspace, view] = await Promise.all([
      digest(JSON.stringify([scope, workspaceId, root])),
      digest(JSON.stringify([scope, workspaceId, viewId, account, root, ""])),
    ]);
    return { workspace, view };
  } catch {
    return;
  }
}
