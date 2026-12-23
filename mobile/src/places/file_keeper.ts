import type { Keeper, Write } from "@/library/edit/keeper";
import { useFiles } from "./files_store";
import { unsavedFile } from "./phone_cache";
import { FilesProblem, type FilePlace, type FileSource, type PhoneFile, type Version } from "./source";
import { changedSince, forgetNote, forgetUnsaved, keepBoth, noteUnsaved, offerUnsaved, offerUnwritten, type Unsaved } from "./unsaved";

export type FileKeeper = Keeper & {
  /** Saves now, and answers with the file as it is saved. Nothing when its last change isn't. */
  saved: () => Promise<PhoneFile | undefined>;
  /** Saves over this one from now on, because the file got another name. */
  follow: (file: PhoneFile) => void;
  /** Keeps the changes as a copy beside a file that changed meanwhile, and goes on with the copy. */
  both: () => Promise<void>;
  /** Forgets the changes, because the file was deleted. */
  drop: () => void;
  /** The file's name while its last change isn't even written down on this phone. */
  behind: () => string | undefined;
};

const open = new Map<FileKeeper, string>();
/** Lists the keeper of an open file until what this returns is called. */
export function listKeeper(placeId: string, keeper: FileKeeper) {
  open.set(keeper, placeId);
  return () => void open.delete(keeper);
}
/** The keepers of the files that are open now, for the places this is true for. */
export const openKeepers = (wanted: (placeId: string) => boolean) => [...open].filter(([, placeId]) => wanted(placeId)).map(([keeper]) => keeper);

export type Told = {
  onSaved: (file: PhoneFile) => void;
  /** Nothing when it is saved again. `changed` when the file isn't what was opened any more. */
  onProblem: (problem?: { message: string; changed: boolean }) => void;
};

/** How long after the last change it is written down on this phone. */
const soon = 700;
/** And how long until a computer gets it. Each time, the file it replaces goes to the Trash there. */
const later = 20_000;

/**
 * Saves a file of Files as it is edited, over the one it came from and only while that one is still what
 * was opened. Until then the changes are kept on this phone. It holds and flushes as the Library's does.
 * `left` says that the file's page is closed, so what goes wrong has to be told somewhere else.
 */
export function makeFileKeeper(
  { place, source, file, folder }: { place: FilePlace; source: FileSource; file: PhoneFile; folder: string },
  told: () => Told,
  left: () => boolean,
): FileKeeper {
  /** The file under its name now, with the size and date that the next save has to find. */
  let target = file;
  const wait = place.kind === "computer" ? later : soon;
  let waiting: Write | undefined;
  /** The change that is on the list as not written down. Saving writes twice, and it is listed once. */
  let listed: Write | undefined;
  let writing = false;
  /** What isn't saved yet, on this phone. */
  let draft: Unsaved | undefined;
  /** The address of the draft that is on its way. */
  let sending: string | undefined;
  /** What was sent without hearing whether it landed. */
  let sent: Version[] = [];
  let changed = false;
  let dropped = false;
  let timers: ReturnType<typeof setTimeout>[] = [];
  // Drafts have a line of their own, so writing one down never waits for a computer.
  let notes: Promise<unknown> = Promise.resolve();
  let line = Promise.resolve();
  let queued = 0;
  const held = new Set<Promise<unknown>>();

  const settle = async () => {
    while (held.size) await Promise.allSettled(held);
  };
  const quiet = () => {
    timers.forEach(clearTimeout);
    timers = [];
  };
  const asDraft = (uri: string): Unsaved => ({ placeId: place.id, file: target, folder, uri, ...(sent.length ? { sent } : {}) });
  /** Writes down again what the draft belongs to, after its file got another name or was saved. */
  const renote = () => {
    if (!draft) return;
    const now = (draft = asDraft(draft.uri));
    notes = notes.then(() => (draft === now ? noteUnsaved(now) : undefined)).catch(() => undefined);
  };
  const tell = (error: unknown) => {
    changed = changedSince(error, place);
    const message = changed
      ? `“${target.name}” ${error instanceof FilesProblem && error.code !== "changed" ? "was moved or deleted" : "changed"} ${place.kind === "computer" ? "on" : "in"} ${place.name} while you were editing it.`
      : error instanceof Error ? error.message : "Try again.";
    told().onProblem({ message: changed ? message : `Not saved. ${message}`, changed });
    // While another save is on its way, that one says how it ended.
    if (!left() || queued) return;
    if (waiting) {
      // The newest change isn't even on this phone's disk, so it is here only as long as Misty stays open.
      if (listed === waiting) return;
      listed = waiting;
      offerUnwritten(place, target.name, message, () => {
        listed = undefined;
        void made.flush();
      }, () => {
        waiting = undefined;
        // What was written down before that is still to be saved.
        void next(save);
      });
    } else if (draft) {
      offerUnsaved(place, source, draft, message, changed);
      draft = undefined;
    }
  };
  const writeNow = async () => {
    const act = waiting;
    waiting = undefined;
    if (!act) return true;
    writing = true;
    const to = unsavedFile(target.name);
    try {
      await act(to.uri);
      const next = asDraft(to.uri);
      await noteUnsaved(next);
      const before = draft;
      draft = next;
      // One that is on its way is still read, so only its note goes.
      if (before) (before.uri === sending ? forgetNote : forgetUnsaved)(before.uri);
      if (dropped) forget();
      // It got another name while this was written.
      else if (next.file !== target) renote();
      return true;
    } catch (error) {
      waiting ??= act;
      tell(error);
      return false;
    } finally {
      writing = false;
    }
  };
  const write = () => {
    const done = notes.then(writeNow);
    notes = done;
    return done;
  };
  const forget = () => {
    if (draft) forgetUnsaved(draft.uri);
    draft = undefined;
  };
  const arrived = (uri: string, now: PhoneFile, as: PhoneFile) => {
    // It can have been renamed while it was on its way.
    target = target.path === as.path ? now : { ...target, size: now.size, modifiedAt: now.modifiedAt };
    changed = false;
    sent = [];
    if (draft?.uri === uri) forget();
    else renote();
    told().onSaved(target);
    told().onProblem(undefined);
    useFiles.getState().changed(place.id);
  };
  const save = async () => {
    quiet();
    await settle();
    if (!(await write()) || !draft || !source.save) return;
    // A file that changed meanwhile is never saved over. The person says what to do with both.
    if (changed) {
      if (left()) tell(new FilesProblem("changed", ""));
      return;
    }
    const [{ uri }, as] = [draft, target];
    sending = uri;
    try {
      arrived(uri, await source.save(as, uri, sent), as);
    } catch (error) {
      if (error instanceof FilesProblem && error.sent) {
        sent = [...sent, error.sent];
        renote();
      }
      tell(error);
    } finally {
      sending = undefined;
      // What was written down meanwhile holds all that this one did.
      if (draft && draft.uri !== uri) forgetUnsaved(uri);
    }
  };
  const next = (act: () => Promise<unknown>) => {
    queued++;
    line = line
      .then(() => {
        queued--;
        return act();
      })
      .then(() => undefined);
    return line;
  };
  const flush = () => {
    // Misty can be closed while an earlier save hangs, so this is written down before the wait.
    void settle().then(write);
    return next(save);
  };
  const made: FileKeeper = {
    drop() {
      quiet();
      waiting = undefined;
      dropped = true;
      forget();
    },
    behind: () => (waiting || writing ? target.name : undefined),
    flush,
    saved: () => flush().then(() => (waiting || writing || draft ? undefined : target)),
    hold(work) {
      held.add(work);
      const done = () => void held.delete(work);
      work.then(done, done);
      return work;
    },
    changed(act) {
      waiting = act;
      dropped = false;
      quiet();
      timers = [
        setTimeout(() => void settle().then(write), soon),
        setTimeout(() => void next(save), wait),
      ];
    },
    follow({ path, name }) {
      // What the page shows is still what was opened, so its size and date stay what the next save has to find.
      target = { ...target, path, name };
      renote();
    },
    both: () =>
      next(async () => {
        await settle();
        if (!(await write()) || !draft) return;
        const { uri } = draft;
        try {
          const kept = await keepBoth(source, draft);
          if (kept.place) {
            // The copy is in another place, so this page can't go on with it.
            if (draft?.uri === uri) forget();
            changed = false;
            told().onProblem({ message: `Kept as “${kept.file.name}” in ${kept.place.name}, because its folder is gone.`, changed: false });
          } else arrived(uri, kept.file, target);
        } catch (error) {
          // Both are still to be kept, so the question stays.
          told().onProblem({ message: `The copy couldn't be saved. ${error instanceof Error ? error.message : ""}`.trim(), changed: true });
        }
      }),
  };
  return made;
}
