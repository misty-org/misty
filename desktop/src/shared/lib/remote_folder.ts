/**
 * A folder on another computer, as one address: `device:<id>:/path` or `ssh:<name>:/path`.
 * It isn't a path on this computer, so nothing here can open it by mistake.
 */
export interface RemoteFolder {
  /** `device:<id>` or `ssh:<name>`, as a repository's host is kept. */
  hostId: string;
  kind: "device" | "ssh";
  /** The device's id, or the name of the SSH server. */
  name: string;
  /** The folder's own path on that computer. */
  path: string;
}

const ADDRESS = /^(device|ssh):([^:/\\\s]{1,300}):((?:\/|[a-zA-Z]:[\\/]|\\\\).*)$/;

export function parseRemoteFolder(folder: string | null | undefined): RemoteFolder | undefined {
  const [, kind, encoded, path] = ADDRESS.exec(folder ?? "") ?? [];
  if (!encoded || !path || (kind !== "device" && kind !== "ssh")) return undefined;
  try {
    const name = decodeURIComponent(encoded);
    return { hostId: `${kind}:${name}`, kind, name, path };
  } catch {
    return undefined;
  }
}

/** The computer a host id names. Nothing for this computer. */
export function parseHostId(hostId: string | null | undefined) {
  const [, kind, name] = /^(device|ssh):(.+)$/s.exec(hostId ?? "") ?? [];
  return name && (kind === "device" || kind === "ssh") ? { kind, name } : undefined;
}

/** The address of a folder on a host. A path on this computer stays as it is. */
export function folderOn(hostId: string | null | undefined, path: string): string {
  const plain = parseRemoteFolder(path)?.path ?? path;
  const host = parseHostId(hostId);
  if (!host) return plain;
  // A colon ends the name, so one inside it is written as %3A.
  return `${host.kind}:${encodeURIComponent(host.name)}:${plain}`;
}

/** The host a folder is on. */
export const hostOf = (folder: string | null | undefined): string =>
  parseRemoteFolder(folder)?.hostId ?? "local";

/** A folder's path on whichever computer it is. */
export const pathOf = (folder: string): string => parseRemoteFolder(folder)?.path ?? folder;

/** Whether this names one folder, here or on another computer, with nothing left to work out. */
export function isAbsoluteFolder(folder: string): boolean {
  const path = pathOf(folder);
  return (
    /^(?:\/|[a-zA-Z]:[\\/]|\\\\)/.test(path) &&
    !path.includes("\0") &&
    !path.split(/[\\/]/).includes("..")
  );
}
