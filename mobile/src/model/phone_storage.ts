import { Directory, Paths } from "expo-file-system";
import { Image } from "expo-image";
import { clearOpened, openedSize } from "@/places/phone_cache";
import { privateFolder } from "@/places/phone/private_data";
import { useAccount } from "./account_store";
import { forgetLinkPreviews } from "./link_previews";
import { forgetPictures } from "./people_pictures";
import { forgetSpaceFiles } from "./space_files";

/** Pictures of pages, and copies of the Library's files that can be had again. */
const libraryFolders = () => ["library", "artifacts", "archives"].map((name) => new Directory(Paths.cache, name));
const folders = () => [...libraryFolders(), ...["people", "attachments"].map((name) => new Directory(Paths.cache, name)), new Directory(privateFolder, "link-cards")];

/** How many bytes Misty keeps only to be quick. */
export const cachedBytes = () => folders().reduce((total, folder) => total + (folder.exists ? (folder.size ?? 0) : 0), openedSize());

/** Takes all of that away. Files kept here, unsaved changes, drafts and settings stay, and what is still being moved goes on. */
export async function clearCached() {
  const { account, others } = useAccount.getState();
  forgetSpaceFiles();
  forgetLinkPreviews();
  forgetPictures([account?.picture, account?.banner, ...others.flatMap((other) => [other.account.picture, other.account.banner])]);
  clearOpened();
  for (const folder of libraryFolders()) if (folder.exists) folder.delete();
  await Promise.all([Image.clearDiskCache(), Image.clearMemoryCache()]);
}
