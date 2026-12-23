export type FileVersion = {
  version: number;
  size: number;
  savedBy: string;
  at: number;
  /** Where its contents are: a file on this phone, or one packed with the app. Absent, it is only on the server. */
  source?: string | number;
};

/** A file in a Space's Library. Everyone in the Space can open and change it. */
export type LibraryFile = {
  id: string;
  spaceId: string;
  /** With its extension, which says what it is. */
  name: string;
  projectId?: string;
  createdBy: string;
  /** Oldest first, and never empty. The last is the one people see. */
  versions: FileVersion[];
};

export type LibrarySort = "updated" | "name" | "size";
