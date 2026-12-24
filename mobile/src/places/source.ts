import type { MapPoint, MediaFacts } from "@misty/work/files/media_facts";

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
  /** Its place keeps it out of sight. On this phone that is also a link, and neither can be copied from there. */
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

export type FilePlaceKind = "computer" | "misty" | "picked" | "photos" | "storage";

/** Something Files opens: a folder on a computer, Misty's own folder, a folder from another app, Photos, or a storage account. */
export type FilePlace = {
  /** Stays the same between launches. A computer's starts with `computerStart`, and a storage account's with `storageStart`. */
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

const storageStart = "storage:";
export const storagePlaceId = (accountId: string) => storageStart + accountId;
export const inStorage = (placeId: string) => placeId.startsWith(storageStart);
/** Whether its files come over the network, so opening one can take a while and folders in it are worth pinning. */
export const isFar = ({ kind }: FilePlace) => kind === "computer" || kind === "storage";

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
    /** The version a save sent before it lost its answer. It may have landed, and then it isn't somebody else's. */
    readonly sent?: Version,
  ) {
    super(message);
  }
}

export const wasStopped = (error: unknown) => error instanceof FilesProblem && error.code === "stopped";

/** What tells one version of a file from another. */
export type Version = Pick<PhoneFile, "size" | "modifiedAt">;
/** Contents on this phone, and the file as it was when they were made. */
export type Brought = {
  uri: string;
  file: PhoneFile;
  /** There is more to it in its place than these contents, as with a Live Photo, so a move leaves it there. */
  part?: boolean;
};

/**
 * Ends a move once the copy is whole: the original goes, but only while all of it is still as it was `copied`. If it
 * stays, the answer says why, to go on after "It stayed because". It can be asked again after a problem.
 */
export type Leave = (copied: readonly PhoneFile[], landed: string) => Promise<string | undefined>;

/**
 * Puts back what was moved to a Trash. What couldn't be put back can be tried again with the problem's `rest`. When
 * some of what was asked for didn't go, `stayed` has those, and why.
 */
export type PutBack = (() => Promise<void>) & { stayed?: { files: readonly PhoneFile[]; problem: FilesProblem } };

/** A picture or video, and where it was taken. */
export type Located = { file: PhoneFile } & MapPoint;

/** Something in a place's trash. */
export type TrashItem = {
  /** The place's own name for it. */
  id: string;
  name: string;
  folder: boolean;
  size: number;
  trashedAt: number;
  /** The folder it was in, or empty where the place doesn't say. */
  from: string;
};
/** Why something can't simply go back: nothing says where it was, that folder is gone, or its name is taken there. */
export type TrashDoubt = { item: TrashItem; why: "unknown" | "gone" | "taken" };
export type Trash = {
  /** The newest first. `cut` when there is more, and nothing where only the service's own page shows it. */
  list: () => Promise<(TrashItem[] & { cut?: boolean }) | undefined>;
  /** What the person should know before these go back. */
  doubts?: (items: readonly TrashItem[]) => Promise<TrashDoubt[]>;
  /** A folder that is gone is made again, and a name that is taken gets a number. */
  putBack: (items: readonly TrashItem[], progress?: Progress, signal?: AbortSignal) => Promise<void>;
  /** Deletes them for good. Without it, that is done somewhere else. */
  erase?: (items: readonly TrashItem[], progress?: Progress, signal?: AbortSignal) => Promise<void>;
};

/**
 * What a place can do. Every kind of place has one, and the pages only ever use this.
 * What isn't there can't be done in that place, so its button isn't shown.
 */
export type FileSource = {
  /**
   * This phone reaches it over the network by itself. Sending there is the slow part, and `put` only moves: a copy
   * inside it goes through this phone, like one to another place.
   */
  far?: boolean;
  /**
   * What a folder holds. A place that takes long hands over what it has so far with `arrived`, longer each time.
   * `hidden` also lists what is out of sight there.
   */
  list: (path: string, signal?: AbortSignal, more?: { arrived?: (files: PhoneFile[]) => void; hidden?: boolean }) => Promise<Listed>;
  /** A small picture, as an address on this phone, or nothing. */
  thumbnail?: (file: PhoneFile, size: number) => Promise<string | undefined>;
  /**
   * Brings the contents to this phone. A folder can't be brought. `fresh` asks for what the file is now, where contents
   * from an earlier time would do for looking at it.
   */
  contents: (file: PhoneFile, progress?: Progress, signal?: AbortSignal, fresh?: boolean) => Promise<Brought>;
  /** What a picture or video says about itself, such as its camera. */
  facts?: (file: PhoneFile) => Promise<MediaFacts | null>;
  /** The pictures and videos that know where they were taken. `told` is given how many were looked at. */
  located?: (told: Progress, signal: AbortSignal) => Promise<Located[]>;
  /** Files whose names match, in this place. */
  find?: (words: string, signal?: AbortSignal) => Promise<Listed>;
  createFolder?: (into: string, name: string) => Promise<PhoneFile>;
  rename?: (file: PhoneFile, name: string) => Promise<PhoneFile>;
  /** Where they go, for the button and the question: a computer's Trash, or gone from this phone. */
  removes?: "trash" | "forever";
  /** What a copy pushes out goes to a trash here, even where something that is deleted doesn't. */
  keepsReplaced?: boolean;
  /** What waits in this place's trash. A place without one has none. */
  trash?: Trash;
  /** iOS asks before it removes anything here, so Misty doesn't ask as well. */
  phoneAsks?: boolean;
  /** Where a Trash can give things back, it answers with a way to do that. */
  remove?: (files: PhoneFile[]) => Promise<PutBack | void>;
  /** The folder's own name on this phone, for a place whose files have an address here. */
  folderId?: string;
  /**
   * Asked before something here is copied to another place, and refuses it where that would put it into itself. A move
   * ends with what it answers. Without it, a move ends with `remove`.
   */
  setOut?: (file: PhoneFile, to: FileSource, into: string, how: "copy" | "move") => Promise<Leave | undefined>;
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
  /**
   * Saves changed contents over the file they came from, and only while that one is still what `file` says. `sent` are
   * versions that this same edit sent before without hearing whether they landed, so finding one of them is no change.
   */
  save?: (file: PhoneFile, uri: string, sent?: readonly Version[]) => Promise<PhoneFile>;
};

/** A place with what can be done in it. */
export type OpenPlace = { place: FilePlace; source: FileSource };
