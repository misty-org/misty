/**
 * A folder on another computer, as one address: `device:<id>:/path` or `ssh:<name>:/path`.
 * It isn't a path on this computer, so nothing here can open it by mistake. A folder on a server that only one of
 * the person's computers can reach has both, as in `device:<id>:ssh:<name>:/path`.
 */
export interface RemoteFolder {
  /** `device:<id>` or `ssh:<name>`, as a repository's host is kept. */
  hostId: string;
  kind: "device" | "ssh";
  /** The device's id, or the name of the SSH server. */
  name: string;
  /** What that computer calls the folder: its path there, or the address of one on a server it reaches. */
  path: string;
}

const ADDRESS =
  /^(device|ssh):([^:/\\\s]{1,300}):((?:\/|[a-zA-Z]:[\\/]|\\\\|ssh:[^:/\\\s]{1,300}:\/).*)$/;

export function parseRemoteFolder(folder: string | null | undefined): RemoteFolder | undefined {
  const [, kind, encoded, path] = ADDRESS.exec(folder ?? "") ?? [];
  if (!encoded || !path || (kind !== "device" && kind !== "ssh")) return undefined;
  if (kind === "ssh" && path.startsWith("ssh:")) return undefined;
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
  const host = parseHostId(hostId);
  const at = parseRemoteFolder(path);
  // A server that this device reaches through the computer stays in the address.
  const plain = at && !(host?.kind === "device" && at.kind === "ssh") ? at.path : path;
  if (!host) return plain;
  // A colon ends the name, so one inside it is written as %3A.
  return `${host.kind}:${encodeURIComponent(host.name)}:${plain}`;
}

/** The host a folder is on. */
export const hostOf = (folder: string | null | undefined): string =>
  parseRemoteFolder(folder)?.hostId ?? "local";

/** Whether only another of the person's computers can open a folder. One on a server opens from here. */
export const isElsewhere = (folder: string | null | undefined): boolean =>
  parseRemoteFolder(folder)?.kind === "device";

/** What the computer in an address calls the folder. */
export const pathOf = (folder: string): string => parseRemoteFolder(folder)?.path ?? folder;

/** A folder's path on the disk that has it, whichever way it is reached. */
export const diskPathOf = (folder: string): string => pathOf(pathOf(folder));

/** The SSH server a folder is on, directly or through another computer. */
export function serverOf(folder: string | null | undefined): string | undefined {
  const at = parseRemoteFolder(folder);
  return at?.kind === "device" ? serverOf(at.path) : at?.name;
}

/** Whether two folders are on the same disk, reached the same way. */
export const sameHost = (one: string, other: string): boolean =>
  hostOf(one) === hostOf(other) && serverOf(one) === serverOf(other);

/** Whether this names one folder, here or on another computer, with nothing left to work out. */
export function isAbsoluteFolder(folder: string): boolean {
  const path = diskPathOf(folder);
  return (
    /^(?:\/|[a-zA-Z]:[\\/]|\\\\)/.test(path) &&
    !path.includes("\0") &&
    !path.split(/[\\/]/).includes("..")
  );
}
