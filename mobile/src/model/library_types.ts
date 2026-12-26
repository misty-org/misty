export type FileVersion = {
  version: number;
  size: number;
  savedBy: string;
  at: number;
  sha256?: string;
  /** Local cached file URI on this phone when downloaded or created locally. */
  source?: string;
};

/** A notebook, a page or another file in a Space's Library. Only what this person may open is here. */
export type LibraryFile = {
  id: string;
  spaceId: string;
  /** With its extension, which says what it is. */
  name: string;
  mime?: string;
  projectId?: string;
  /** It holds pages. */
  notebook?: boolean;
  notebookId?: string;
  /** Its emoji. */
  icon?: string;
  position?: number;
  createdAt?: number;
  /** Its own switch. In a notebook, on means that it follows the notebook. */
  shared?: boolean;
  /** Everyone in the Space can open it. */
  open?: boolean;
  createdBy: string;
  /** Who changed it last, and when. A new name or a restored version counts too. */
  updatedBy?: string;
  updatedAt?: number;
  /** The one people see. After a restore it isn't the newest. */
  currentVersion?: number;
  lastVersion?: number;
  /** How many versions the server keeps. */
  versionCount?: number;
  /** The versions this phone has read, oldest first, and never empty. */
  versions: FileVersion[];
};

/** A change of where something is, or of who can see it. */
export type LibraryPlace = {
  notebook?: boolean;
  /** "" takes it out of its notebook. */
  notebookId?: string;
  shared?: boolean;
  icon?: string;
  /** The page it is put inside, which keeps it out of the lists. */
  pageId?: string;
};
