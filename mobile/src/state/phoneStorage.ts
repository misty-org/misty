import { Directory, Paths } from "expo-file-system";
import { Image } from "expo-image";
import { dropPages } from "@/features/library/contents";
import { privateFolder } from "@/state/privateFolder";
import { forgetProofFiles } from "@/features/build/chat_work/proofFiles";
import { useAccount } from "./accountStore";
import { forgetLinkPreviews } from "./linkPreviews";
import { forgetPictures } from "./peoplePictures";
import { forgetSpaceFiles } from "./spaceFiles";

/** Pictures of pages, and copies of the Library's files that can be had again. */
const libraryFolders = () => ["library", "artifacts"].map((name) => new Directory(Paths.cache, name));
const folders = () => [...libraryFolders(), ...["people", "attachments", "proof"].map((name) => new Directory(Paths.cache, name)), new Directory(privateFolder, "link-cards")];

/** How many bytes Misty keeps only to be quick. */
export const cachedBytes = () => folders().reduce((total, folder) => total + (folder.exists ? (folder.size ?? 0) : 0), 0);

/** Lets go of the pictures an account's files, people and pages were shown with, before another account is open. */
export async function dropPictures() {
  dropPages();
  await Promise.allSettled([Image.clearMemoryCache(), Image.clearDiskCache()]);
}

/** Takes all of that away. Drafts and settings stay. */
export async function clearCached() {
  const { account, others } = useAccount.getState();
  forgetSpaceFiles();
  forgetProofFiles();
  forgetLinkPreviews();
  forgetPictures([account?.picture, account?.banner, ...others.flatMap((other) => [other.account.picture, other.account.banner])]);
  for (const folder of libraryFolders()) if (folder.exists) folder.delete();
  await Promise.all([Image.clearDiskCache(), Image.clearMemoryCache()]);
}
