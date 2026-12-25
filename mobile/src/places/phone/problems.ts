import { FilesProblem } from "@/places/source";
import { phoneWord } from "@/shell/this_phone";

const system = process.env.EXPO_OS === "android" ? "Android" : "iOS";

/** What a person reads for each code of the folders module. `item` is what it was about, `place` where that is. */
const sentences: Record<string, (item: string, place: string) => string> = {
  folder: (_, place) =>
    `Misty can't open “${place}” any more. It may have been moved or deleted, or Misty may have lost its access. Add it again, or remove it from the list.`,
  gone: (item) => `“${item}” isn't there any more. It may have been moved or deleted.`,
  closed: (item) => `${system} doesn't let Misty do this with “${item}”.`,
  read_only: (_, place) => `Nothing in “${place}” can be changed.`,
  full: () => "There isn't enough room. Free up some space, then try again.",
  offline: (item) => `“${item}” isn't on this ${phoneWord} yet, and it couldn't be fetched. Check your connection, then try again.`,
  changed: (item) => `“${item}” was changed somewhere else after you opened it, so your changes weren't saved over it. Save them as a new file.`,
  newer: (item) => `“${item}” changed after you were asked, so it wasn't replaced. Try again to keep both.`,
  link: (item) => `“${item}” leads to another place, so Misty doesn't open it here.`,
  into_itself: (item) => `“${item}” can't go into itself. Choose another folder.`,
  beside: (item) => `“${item}” is in this folder already.`,
  uncopied: (item) => `The copy of “${item}” isn't there any more, so the original stayed.`,
  own: () => "Misty's own folder is already in Files. Choose another folder.",
  stopped: () => "Stopped.",
  failed: (item) => `Something went wrong with “${item}”. Try again.`,
};

export const problem = (code: string, item: string, place = item) =>
  new FilesProblem(code, (sentences[code] ?? sentences.failed!)(item, place));

/** Gives work's failure a sentence. */
export async function explained<Answer>(work: Promise<Answer>, item: string, place = item): Promise<Answer> {
  try {
    return await work;
  } catch (error) {
    if (error instanceof FilesProblem) throw error;
    const code = (error as { code?: unknown } | undefined)?.code;
    throw problem(typeof code === "string" && code in sentences ? code : "failed", item, place);
  }
}

/** Ends the wait as soon as it is stopped, whether or not the work itself can stop. */
export async function unlessStopped<Answer>(work: Promise<Answer>, signal?: AbortSignal): Promise<Answer> {
  if (!signal) return work;
  let stop = () => {};
  const stopped = new Promise<never>((_, reject) => {
    stop = () => reject(problem("stopped", ""));
    if (signal.aborted) stop();
    else signal.addEventListener("abort", stop);
  });
  try {
    return await Promise.race([work, stopped]);
  } finally {
    signal.removeEventListener("abort", stop);
  }
}
