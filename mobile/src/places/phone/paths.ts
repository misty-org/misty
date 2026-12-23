import { FilesProblem, type PhoneFile } from "@/places/source";

/** Every place on this phone starts here. */
export const root = "/";

export const folderOf = (path: string) => path.slice(0, path.lastIndexOf("/")) || root;

/** Refuses to put a folder into itself, or into one of its own folders. */
export function checkInto(files: PhoneFile[], into: string) {
  const itself = files.find(({ folder, path }) => folder && `${into}/`.startsWith(`${path}/`));
  if (itself) throw new FilesProblem("into_itself", `“${itself.name}” can't go into itself. Choose another folder.`);
}

/** A name as it can be kept, or the reason it can't. */
export function checkedName(name: string) {
  const kept = name.trim();
  if (!kept) throw new FilesProblem("name", "Enter a name.");
  if (kept.includes("/")) throw new FilesProblem("name", "A name can't have a slash in it.");
  if (kept.startsWith(".")) throw new FilesProblem("name", "A name can't start with a dot, because it would be hidden.");
  return kept;
}

/** The name of something added from elsewhere, changed only where it has to be. */
export const keepableName = (name: string) => name.replace(/\//g, "-").replace(/^[.\s]+/, "").trim() || "File";
