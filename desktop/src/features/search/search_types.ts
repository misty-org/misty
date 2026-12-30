import type { FoundHit, SearchKind } from "@misty/work/search/search_types";
import type { ReactNode } from "react";
import type { Artifact } from "@/features/spaces";
import type { Part } from "@/features/search";

export type { SearchKind };

export type OpenIn = "left" | "right" | "up" | "down";

export const searchKinds: { id: SearchKind; label: string; placeholder: string }[] = [
  { id: "all", label: "All", placeholder: "Search anything, or type / for commands" },
  { id: "workspaces", label: "Build & Bots", placeholder: "Search threads, Bots, and Automations" },
  { id: "chats", label: "Social", placeholder: "Search messages" },
  { id: "space", label: "This Space", placeholder: "Search this Space" },
  { id: "settings", label: "Settings", placeholder: "Search settings" },
  { id: "commands", label: "Commands", placeholder: "Search commands" },
  { id: "messages", label: "Messages", placeholder: "Search messages in every Space" },
  { id: "files", label: "Files", placeholder: "Search files" },
  { id: "tabs", label: "Open tabs", placeholder: "Search open tabs and Browser tabs" },
];

export interface SearchHitAction {
  id: string;
  label: string;
  mark: ReactNode;
  keys?: string[];
  run(): void | Promise<void>;
}

export interface SearchDrilldown {
  id: string;
  label: string;
  placeholder: string;
  icon?: ReactNode;
  items(query: string): SearchHit[];
}

export interface SearchHit extends FoundHit {
  icon: ReactNode;
  localOnly?: boolean;
  dot?: "waiting" | "working";
  checked?: boolean;
  openIn?(place: OpenIn): void;
  link?: string;
  preview?: SearchPreview;
  drilldown?: SearchDrilldown;
  actions?: () => SearchHitAction[];
  open(): void | Promise<void>;
}

export interface SearchPreview {
  quote?: Part[];
  facts?: { label: string; value: string }[];
  message?: { spaceId: string; id: string };
  task?: { spaceId: string; id: string };
  artifact?: Artifact;
}
