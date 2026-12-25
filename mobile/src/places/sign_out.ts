import { Image } from "expo-image";
import { dropPages } from "@/library/contents";
import { phoneWord } from "@/shell/this_phone";
import { endCopies } from "./copy_list";
import { openKeepers } from "./file_keeper";
import { forgetSources } from "./file_places";
import { useFiles } from "./files_store";
import { forgetKept } from "./kept_items";
import { forgetFolders } from "./known_folders";
import { forgetOpened } from "./phone_cache";
import { mistyFolder } from "./phone";
import { forgetPins } from "./pins";
import { forgetTrashed } from "./removing";
import { FilesProblem, onComputer } from "./source";
import { forgetTransfers } from "./transfers";
import { forgetUnsaved, mineName, unsavedOf } from "./unsaved";

/** How long to wait for computers to take the last changes, in milliseconds. */
const longest = 10_000;

/** Lets go of what was opened from the person's computers and storage. */
async function dropOpened() {
  forgetSources();
  forgetOpened();
  dropPages();
  await Promise.allSettled([Image.clearMemoryCache(), Image.clearDiskCache()]);
}

/** Saves what is open. Computers get ten seconds to take it. */
async function flushOpen() {
  const keepers = openKeepers(onComputer);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const enough = new Promise<void>((resolve) => (timer = setTimeout(resolve, longest)));
  await Promise.race([Promise.allSettled(keepers.map((keeper) => keeper.flush())), enough]);
  clearTimeout(timer);
  return keepers;
}

function checkWritten(keepers: ReturnType<typeof openKeepers>) {
  const behind = keepers.map((keeper) => keeper.behind()).find(Boolean);
  if (behind) throw new FilesProblem("unsaved", `Your last changes to “${behind}” are still being written down. Make sure there is room on this ${phoneWord}, then try again.`);
}

/**
 * Makes room for another account while this one stays signed in. Opened files go, and so do copies that were going on.
 * Changes no computer has yet, pins and how folders are shown stay in this account's own folder. It throws when a
 * change couldn't be written down.
 */
export async function setComputersAside() {
  checkWritten(await flushOpen());
  endCopies(onComputer);
  await dropOpened();
}

/**
 * Clears what Files keeps from the person's computers on this phone. Signing out calls it while the sign-in still
 * works, and leaves the pages of Files afterwards.
 *
 * A change that no computer has yet is never thrown away without a word. Open files are saved first, which gets ten
 * seconds. If some changes still aren't on their computer after that, this clears nothing and answers with the names
 * of their files. Ask the person then, and call it again with their choice:
 * - "keep" puts them in Misty's folder on this phone, as "Notes (my changes).md". Use it too when there is nobody to
 *   ask, such as when the server ended the sign-in.
 *   Android has no such folder yet. There they stay in Misty's own storage, which no page shows to anyone else, and come
 *   up again when the same computers do.
 * - "discard" loses them, so it needs a clear yes.
 *
 * With an empty answer everything is cleared: opened files, pictures of them, folder lists, copies that were going on
 * (which also stop on the computers), the last things put in a Trash, pinned folders, their stars, labels and places in
 * albums, what was opened last, the list of transfers, and how each computer's files were shown. What the person copied to this phone stays, and so do Photos and folders from other apps.
 *
 * It throws a `FilesProblem` with words for the person when a change couldn't be kept, for example without room for
 * it. Don't sign out then. It can be called again, and keeps nothing twice.
 */
export async function forgetComputers(unsaved?: "keep" | "discard"): Promise<string[]> {
  const keepers = await flushOpen();
  const changes = await unsavedOf(onComputer);
  if (unsaved !== "discard") checkWritten(keepers);
  if (changes.length && !unsaved) return changes.map(({ file }) => file.name);
  const misty = mistyFolder();
  const stay = unsaved === "keep" && !misty?.source.add;
  if (changes.length && unsaved === "keep" && misty?.source.add) {
    try {
      for (const { file, uri } of changes) {
        await misty.source.add(uri, mineName(file.name), misty.place.root);
        forgetUnsaved(uri);
      }
    } finally {
      useFiles.getState().changed(misty.place.id);
    }
  }

  // The person can have gone on writing in the meantime.
  if (unsaved !== "discard" && (openKeepers(onComputer).some((keeper) => keeper.behind()) || (!stay && (await unsavedOf(onComputer)).length)))
    return forgetComputers(unsaved);

  // From here on, nothing is left that only this phone has, apart from what stays.
  if (!stay) keepers.forEach((keeper) => keeper.drop());
  endCopies(onComputer);
  if (!stay) changes.forEach(({ uri }) => forgetUnsaved(uri));
  forgetTrashed(onComputer);
  forgetFolders(onComputer);
  useFiles.getState().forgetViews(onComputer);
  forgetPins(onComputer);
  forgetKept(onComputer);
  forgetTransfers(onComputer);
  await dropOpened();
  return [];
}
