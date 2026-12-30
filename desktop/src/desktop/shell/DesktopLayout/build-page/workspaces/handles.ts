import { canonicalWorkspacePath } from "@/desktop/shell/DesktopLayout/build-page/workspaces_helpers";

/** Stands for something whose name holds a path that must not be told. It says nothing to anyone but this computer. */
export async function handleOf(name: string) {
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(name));
  return Array.from(new Uint8Array(hash, 0, 16), (byte) => byte.toString(16).padStart(2, "0")).join(
    "",
  );
}

export const folderHandle = (path: string) => handleOf(canonicalWorkspacePath(path));
