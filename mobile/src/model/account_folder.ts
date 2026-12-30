import { Directory, File } from "expo-file-system";
import { privateFolder } from "@/model/private_folder";
import { saved } from "./account_saved";

let keeping = true;
/** Whether what stores and pages want to keep is still the open account's. It isn't once that account leaves the screen. */
export const isKeeping = () => keeping;
export const setKeeping = (on: boolean) => void (keeping = on);

const nobody = "nobody";
const folderOf = (id: string) => new Directory(privateFolder, "accounts", encodeURIComponent(id));

/** A folder of the open account's own, so nothing in it shows in another account on this phone. */
export const accountFolder = (name: "links") => new Directory(folderOf(saved.account?.id ?? nobody), name);

/** Where a store's values are kept. */
export const accountFile = (name: string) => new File(folderOf(saved.account?.id ?? nobody), "kept", `${name}.json`);

/** Takes away what an account kept here. */
export function forgetAccountFolder(id: string) {
  const folder = folderOf(id);
  if (folder.exists) folder.delete();
}
