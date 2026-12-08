import { FileText, LayoutGrid, type LucideIcon } from "lucide-react";

export interface LibraryApp {
  id: string;
  name: string;
  icon: LucideIcon;
}

/** The Library's apps, in rail order. Add one here and it gets an icon in the rail. */
export const libraryApps: readonly LibraryApp[] = [
  { id: "all", name: "All", icon: LayoutGrid },
  { id: "docs", name: "Docs", icon: FileText },
];

export function libraryAppById(id: string | null): LibraryApp {
  return libraryApps.find((app) => app.id === id) ?? libraryApps[0];
}
