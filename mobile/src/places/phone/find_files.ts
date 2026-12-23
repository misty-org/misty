import { namesWith } from "@/places/file_words";
import type { Listed, PhoneFile } from "@/places/source";
import { root } from "./paths";
import { problem } from "./problems";

const most = 500;

/** Looks through a place, folder by folder, for names with every one of the words. A folder that can't be opened is passed over. */
export async function findFiles(list: (path: string) => Promise<PhoneFile[]>, words: string, signal?: AbortSignal): Promise<Listed> {
  const matches = namesWith(words);
  const found: PhoneFile[] = [];
  if (!words.trim()) return found;
  const folders = [root];
  for (let folder = folders.shift(); folder !== undefined && found.length < most; folder = folders.shift()) {
    const files = folder === root ? await list(folder) : await list(folder).catch(() => []);
    if (signal?.aborted) throw problem("stopped", "");
    for (const file of files) {
      if (file.folder) folders.push(file.path);
      if (matches(file.name)) found.push(file);
    }
  }
  return Object.assign(found.slice(0, most), { cut: found.length >= most });
}
