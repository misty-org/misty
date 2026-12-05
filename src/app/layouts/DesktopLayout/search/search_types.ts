import type { ReactNode } from "react";
import type { Part } from "./search_rank";

export type OpenIn = "tab" | "left" | "right" | "up" | "down";

export type SearchKind =
  | "all"
  | "chats"
  | "space"
  | "learn"
  | "apps"
  | "settings"
  | "commands"
  | "files"
  | "messages"
  | "web";

export const searchKinds: { id: SearchKind; label: string; placeholder: string }[] = [
  { id: "all", label: "All", placeholder: "Search" },
  { id: "chats", label: "Chats", placeholder: "Search chats" },
  { id: "space", label: "Space", placeholder: "Search this Space" },
  { id: "learn", label: "Lessons", placeholder: "Search lessons" },
  { id: "apps", label: "Apps", placeholder: "Search apps" },
  { id: "settings", label: "Settings", placeholder: "Search settings" },
  { id: "commands", label: "Commands", placeholder: "Search commands" },
  { id: "messages", label: "Messages", placeholder: "Search messages in every Space" },
  { id: "files", label: "Files", placeholder: "Search files" },
  { id: "web", label: "Web", placeholder: "Search the web, tabs and history" },
];

export interface SearchHit {
  id: string;
  kind: Exclude<SearchKind, "all">;
  group: string;
  title: string;
  detail?: string;
  excerpt?: Part[];
  icon: ReactNode;
  updatedAt?: string;
  match: number;
  shortcutId?: string;
  also?: SearchKind[];
  openIn?(place: OpenIn): void;
  link?: string;
  preview?: SearchPreview;
  open(): void | Promise<void>;
}

export interface SearchPreview {
  quote?: Part[];
  facts?: { label: string; value: string }[];
  page?: string;
  live?: boolean;
  muted?: boolean;
  message?: { spaceId: string; id: string };
  task?: { spaceId: string; id: string };
  file?: { path: string; name: string; modifiedMs: number };
}
