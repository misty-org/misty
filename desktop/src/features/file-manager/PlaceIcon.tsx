import {
  Clock,
  Cloud,
  Download,
  FileText,
  Film,
  Folder,
  HardDrive,
  House,
  Images,
  Laptop,
  MapPinned,
  Monitor,
  MonitorDown,
  Network,
  Star,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import { TagDot, tagToneName } from "@misty/ui";
import type { Album, Places, Source, SourcePlaces } from "@/features/files";
import { pathSegments } from "./browser_parts";
import type { FilesPlace } from "./model";

export const listIcons = {
  recent: Clock,
  starred: Star,
  screenshots: MonitorDown,
  videos: Film,
  map: MapPinned,
  trash: Trash2,
} satisfies Partial<Record<FilesPlace["kind"], LucideIcon>>;

export const homeIcons = {
  home: House,
  desktop: Monitor,
  documents: FileText,
  downloads: Download,
} as const;

export function sourceIcon(source: Source): LucideIcon {
  if (source.kind === "bucket" || source.kind === "cloud_drive") return Cloud;
  if (source.kind === "network") return Network;
  return Folder;
}

/** The icon a place's row wears in the sidebar. */
export function PlaceIcon({
  place,
  places,
  sources,
}: {
  place: FilesPlace;
  places: Places | null;
  sources: SourcePlaces | null;
}) {
  if (place.kind === "tag") return <TagDot color={place.color} label={tagToneName(place.color)} />;
  let Icon: LucideIcon = Folder;
  if (place.kind === "album") Icon = Images;
  else if (place.kind === "source") {
    const source = sources?.sources.find((each) => each.id === place.source);
    if (source && !place.path) Icon = sourceIcon(source);
  } else if (place.kind === "disk") {
    const home = (Object.keys(homeIcons) as (keyof typeof homeIcons)[]).find(
      (key) => places?.[key] === place.path,
    );
    if (home) Icon = homeIcons[home];
    else if (places?.drives.some((drive) => drive.path === place.path)) Icon = HardDrive;
  } else if (place.kind === "computer") {
    if (!place.path) Icon = Laptop;
  } else Icon = listIcons[place.kind];
  return <Icon />;
}

/** An album goes by its name now; the one a tab was opened with may be older. */
export function placeName(
  place: FilesPlace,
  places: Places | null,
  albums: Album[] | null,
): string {
  if (place.kind === "album")
    return albums?.find((album) => album.id === place.id)?.name ?? place.name;
  if (place.kind === "map") return "Map";
  return pathSegments(place, places, () => undefined).at(-1)?.label ?? "Files";
}
