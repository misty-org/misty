import type { FoundHit, SearchKind } from "@misty/work/search/search_types";
import type { ReactNode } from "react";
import type { Artifact } from "@/features/spaces";
import type { Part } from "@/features/search";

export type { SearchKind };

export type OpenIn = "left" | "right" | "up" | "down";

export const searchKinds: { id: SearchKind; label: string; placeholder: string }[] = [
  { id: "all", label: "All", placeholder: "Search" },
  { id: "workspaces", label: "Workspaces", placeholder: "Search workspaces and open tabs" },
  { id: "chats", label: "Social", placeholder: "Search messages" },
  { id: "space", label: "Space", placeholder: "Search this Space" },
  { id: "settings", label: "Settings", placeholder: "Search settings" },
  { id: "commands", label: "Commands", placeholder: "Search commands" },
  { id: "messages", label: "Messages", placeholder: "Search messages in every Space" },
  { id: "files", label: "Files", placeholder: "Search files" },
];

export interface SearchHit extends FoundHit {
  icon: ReactNode;
  localOnly?: boolean;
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
