import {
  Blocks,
  FileText,
  LayoutGrid,
  PenTool,
  Presentation,
  Sheet,
  type LucideIcon,
} from "lucide-react";

export interface LibraryApp {
  id: string;
  name: string;
  icon: LucideIcon;
}

/** The Library's apps, in rail order. Add one here and it gets an icon in the rail. */
export const libraryApps: readonly LibraryApp[] = [
  { id: "all", name: "All", icon: LayoutGrid },
  { id: "docs", name: "Docs", icon: FileText },
  { id: "slides", name: "Slides", icon: Presentation },
  { id: "sheets", name: "Sheets", icon: Sheet },
  { id: "canvas", name: "Canvas", icon: Blocks },
  { id: "whiteboard", name: "Whiteboard", icon: PenTool },
];

export function libraryAppById(id: string | null): LibraryApp {
  return libraryApps.find((app) => app.id === id) ?? libraryApps[0];
}
