import { usePlacesStore } from "./sidebar/use_files_places";

const WINDOWS_DRIVE = /^(?:[A-Za-z]:|\\\\[^\\/]+[\\/][^\\/]+)/;

/**
 * Where the drive that holds a path of this computer starts, or nothing for the computer's own.
 * Anything under /Volumes counts as a drive of its own, listed or not.
 */
export function driveOf(path: string): string {
  const letter = WINDOWS_DRIVE.exec(path)?.[0];
  if (letter) return letter.toLowerCase();
  const { places, sourcePlaces } = usePlacesStore.getState();
  const mounts = [
    ...(places?.drives ?? []).map((drive) => drive.path),
    ...(sourcePlaces?.volumes ?? []).map((volume) => volume.mount),
    /^\/Volumes\/[^/]+/.exec(path)?.[0] ?? "",
  ].map((mount) => mount.replace(/\/+$/, ""));
  return mounts
    .filter((mount) => path === mount || path.startsWith(`${mount}/`))
    .reduce((longest, mount) => (mount.length > longest.length ? mount : longest), "");
}
