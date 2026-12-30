import type { Part } from "./search_rank";

export type SearchKind =
  | "workspaces"
  | "all"
  | "chats"
  | "space"
  | "settings"
  | "commands"
  | "files"
  | "messages"
  | "tabs";

/** Something a search found, without how an app draws or opens it. */
export interface FoundHit {
  id: string;
  kind: Exclude<SearchKind, "all">;
  /** The heading it stands under. */
  group: string;
  title: string;
  detail?: string;
  /** The words around what matched, when that isn't the title. */
  excerpt?: Part[];
  updatedAt?: string;
  match: number;
  shortcutId?: string;
  also?: SearchKind[];
}
