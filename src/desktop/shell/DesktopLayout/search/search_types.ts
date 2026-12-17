import type { ReactNode } from "react";
import type { Artifact } from "@/features/spaces";
import type { Part } from "@/features/search";

export type OpenIn = "tab" | "left" | "right" | "up" | "down";

export type SearchKind =
  | "workspaces"
  | "all"
  | "chats"
  | "space"
  | "apps"
  | "settings"
  | "commands"
  | "files"
  | "messages";

export const searchKinds: { id: SearchKind; label: string; placeholder: string }[] = [
  { id: "all", label: "All", placeholder: "Search" },
  { id: "workspaces", label: "Workspaces", placeholder: "Search workspaces and open tabs" },
  { id: "chats", label: "Chats", placeholder: "Search chats" },
  { id: "space", label: "Space", placeholder: "Search this Space" },
  { id: "apps", label: "Apps", placeholder: "Search apps" },
  { id: "settings", label: "Settings", placeholder: "Search settings" },
  { id: "commands", label: "Commands", placeholder: "Search commands" },
  { id: "messages", label: "Messages", placeholder: "Search messages in every Space" },
  { id: "files", label: "Files", placeholder: "Search files" },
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
  localOnly?: boolean;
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
  message?: { spaceId: string; id: string };
  task?: { spaceId: string; id: string };
  artifact?: Artifact;
}
