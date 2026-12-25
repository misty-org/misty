import { Directory, File } from "expo-file-system";
import { moveAll, privateFolder } from "@/model/private_folder";
import { saved } from "./account_saved";

let keeping = true;
/** Whether what stores and pages want to keep is still the open account's. It isn't once that account leaves the screen. */
export const isKeeping = () => keeping;
export const setKeeping = (on: boolean) => void (keeping = on);

const nobody = "nobody";
const folderOf = (id: string) => new Directory(privateFolder, "accounts", encodeURIComponent(id));

/** Earlier versions kept one account's things for the whole phone. They go to the one that is open. */
function takeOld(name: string, now: Directory) {
  const before = new Directory(privateFolder, name);
  if (!before.exists) return;
  for (const item of before.list()) if (item instanceof Directory) moveAll(item, new Directory(now, item.name));
  moveAll(before, now);
}

/** A folder of the open account's own, so nothing in it shows in another account on this phone. */
export function accountFolder(name: "links"): Directory {
  const id = saved.account?.id;
  const folder = new Directory(folderOf(id ?? nobody), name);
  if (id) takeOld(name, folder);
  return folder;
}

/** Where a store's values are kept. One that an earlier version kept for the whole phone goes to the open account. */
export function accountFile(name: string): File {
  const id = saved.account?.id;
  const folder = new Directory(folderOf(id ?? nobody), "kept");
  const file = new File(folder, `${name}.json`);
  const before = new File(privateFolder, "kept", `${name}.json`);
  if (id && before.exists && !file.exists) {
    folder.create({ intermediates: true, idempotent: true });
    before.moveSync(folder);
  }
  return file;
}

/** Takes away what an account kept here. */
export function forgetAccountFolder(id: string) {
  const folder = folderOf(id);
  if (folder.exists) folder.delete();
}
