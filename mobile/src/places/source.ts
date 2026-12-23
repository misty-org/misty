/** A file or folder in Files, wherever it is. */
export type PhoneFile = {
  /** Where it is, in the words of its place: a path, or a picture's id. Unique in its place. */
  path: string;
  name: string;
  folder: boolean;
  /** In bytes. Photos doesn't say it, so it is 0 there and never shown. */
  size: number;
  modifiedAt: number;
  /** It can be opened and copied, but not changed or removed here. */
  readOnly?: boolean;
  /** Its computer keeps it out of sight. */
  hidden?: boolean;
  /** Finder's tags on its computer. */
  tags?: { name: string; color: number }[];
};

/** Something on its way to a folder: a file in a place, or one from this phone, whose `path` is its address. */
export type Going = Pick<PhoneFile, "path" | "name" | "folder" | "size"> & { modifiedAt?: number };

/**
 * What the person chose to replace: the `path` of what goes there, and what it takes the place of. A name that isn't
 * in here and is taken all the same gets a number.
 */
export type Over = Map<string, PhoneFile>;

/** What a folder holds or a search found. `cut` when there is more than this. */
export type Listed = PhoneFile[] & { cut?: boolean };

export type FilePlaceKind = "computer" | "misty" | "picked" | "photos";

/** Something Files opens: a folder on a computer, Misty's own folder, a folder from another app, or Photos. */
export type FilePlace = {
  /** Stays the same between launches. A computer's starts with `computerStart`. */
  id: string;
  kind: FilePlaceKind;
  name: string;
  /** Where it starts. */
  root: string;
  /** The computer it is on. Only for `computer`. */
  computerId?: string;
};

const computerStart = "computer:";
export const computerPlaceId = (computerId: string) => computerStart + computerId;
/** Whether what is in this place came from one of the person's computers. */
export const onComputer = (placeId: string) => placeId.startsWith(computerStart);

export type Progress = (done: number, total: number) => void;

/** Something that takes a while, tells how far it is and can be stopped. */
export type Work = (progress?: Progress, signal?: AbortSignal) => Promise<void>;

/**
 * Why something didn't happen. `code` is a relay or computer code from the contract, or one of this phone's own.
 * "stopped" always means that the person stopped it or said no, so nobody has to be told.
 */
export class FilesProblem extends Error {
  constructor(
    readonly code: string,
    message: string,
    /**
     * What trying again does when a part is done already: only the rest. `null` when nobody can tell what is done, so
     * trying again could do it twice. Without either, trying again is the same work anew.
     */
    readonly rest?: Work | null,
  ) {
    super(message);
  }
}

export const wasStopped = (error: unknown) => error instanceof FilesProblem && error.code === "stopped";

/** Puts back what was moved to a Trash. What couldn't be put back can be tried again with the problem's `rest`. */
export type PutBack = () => Promise<void>;

/**
 * What a place can do. Every kind of place has one, and the pages only ever use this.
 * What isn't there can't be done in that place, so its button isn't shown.
 */
export type FileSource = {
  /**
   * What a folder holds. A place that takes long hands over what it has so far with `arrived`, longer each time.
   * `hidden` also lists what a computer keeps out of sight.
   */
  list: (path: string, signal?: AbortSignal, more?: { arrived?: (files: PhoneFile[]) => void; hidden?: boolean }) => Promise<Listed>;
  /** A small picture, as an address on this phone, or nothing. */
  thumbnail?: (file: PhoneFile, size: number) => Promise<string | undefined>;
  /** Brings the contents to this phone and gives their address. A folder can't be brought. */
  contents: (file: PhoneFile, progress?: Progress, signal?: AbortSignal) => Promise<string>;
  /** Files whose names match, in this place. */
  find?: (words: string, signal?: AbortSignal) => Promise<Listed>;
  createFolder?: (into: string, name: string) => Promise<PhoneFile>;
  rename?: (file: PhoneFile, name: string) => Promise<PhoneFile>;
  /** Where they go, for the button and the question: a computer's Trash, or gone from this phone. */
  removes?: "trash" | "forever";
  /** iOS asks before it removes anything here, so Misty doesn't ask as well. */
  iosAsks?: boolean;
  /** Where a Trash can give things back, it answers with a way to do that. */
  remove?: (files: PhoneFile[]) => Promise<PutBack | void>;
  /**
   * What in a folder already has the names of these, by the `path` of what goes there. `here` says that they are in
   * this place already. Without it, a taken name always gets a number, as in Photos.
   */
  taken?: (files: readonly Going[], into: string, here: boolean) => Promise<Over>;
  /**
   * Copies or moves inside this place. Replaces only what is in `over`, and only once the new one is whole. Any other
   * taken name gets a number. A computer counts bytes, a folder on this phone files.
   */
  put?: (files: PhoneFile[], into: string, how: "copy" | "move", progress?: Progress, signal?: AbortSignal, over?: Over) => Promise<void>;
  /** Makes a copy beside each of them. */
  duplicate?: (files: PhoneFile[]) => Promise<void>;
  /** Adds a file from this phone. It takes the place of `over`, and never of anything else. */
  add?: (uri: string, name: string, into: string, progress?: Progress, signal?: AbortSignal, over?: PhoneFile) => Promise<PhoneFile>;
  /** Gives a folder that is whole now the name of the one beside it that it replaces. It can be asked again after a problem. */
  swap?: (path: string, over: PhoneFile) => Promise<void>;
  /** Saves a changed file over the one it came from, and only if that one is still what was opened. */
  save?: (file: PhoneFile, uri: string) => Promise<PhoneFile>;
};
