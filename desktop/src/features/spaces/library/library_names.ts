import { fileTitle } from "@misty/work/files/file_kinds";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";

const mostBytes = 200;

/** A title as a file may be called. */
export function fileSafe(title: string): string {
  let name = title
    // eslint-disable-next-line no-control-regex
    .replace(/[\\/\u0000-\u001f\u007f]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  name = name.replace(/^\.+/, "").trim();
  while (new TextEncoder().encode(name).length > mostBytes) name = [...name].slice(0, -1).join("");
  return name;
}

/** The file's name with a new title. What its title hides, the ending of what Misty makes, stays. */
export function fileNameFor(current: string, title: string): string {
  const shown = fileTitle(current);
  const ending = current.slice(shown.length);
  const wanted = fileSafe(title) || shown;
  return wanted.toLowerCase().endsWith(ending.toLowerCase()) && ending
    ? wanted
    : `${wanted}${ending}`;
}

const renamed = new Set<(artifact: Artifact) => void>();

/** Someone here gave it another name, so an open page shows it as its title at once. */
export const announceRenamed = (artifact: Artifact) =>
  renamed.forEach((listener) => listener(artifact));
export function onRenamed(listener: (artifact: Artifact) => void) {
  renamed.add(listener);
  return () => void renamed.delete(listener);
}
