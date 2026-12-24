import type { ArtifactSortDirection, ArtifactSortOrder } from "@misty/work/files/library_list";

export type FileVersion = {
  version: number;
  size: number;
  savedBy: string;
  at: number;
  sha256?: string;
  /** Local cached file URI on this phone when downloaded or created locally. */
  source?: string;
};

/** A file in a Space's Library. Everyone in the Space can open and change it. */
export type LibraryFile = {
  id: string;
  spaceId: string;
  /** With its extension, which says what it is. */
  name: string;
  mime?: string;
  projectId?: string;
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

export type LibrarySort = ArtifactSortOrder;
export type LibraryDirection = ArtifactSortDirection;
