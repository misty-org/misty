import {
  ChartPie,
  Cloud,
  Copy,
  Files,
  Folder,
  FolderSearch,
  FolderSync,
  History,
  Images,
  Laptop,
  Network,
  PencilLine,
  Plus,
  RefreshCw,
  Share2,
  X,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  NavList,
  NavRow,
  notify,
  OverflowFadeText,
  Text,
} from "@misty/ui";
import { sourcesAPI, type Source, type SourcePlaces } from "@/features/files";
import { CopiesDialog } from "./dialogs/CopiesDialog";
import { KeepCopyDialog } from "./dialogs/KeepCopyDialog";
import { SizesDialog } from "./dialogs/SizesDialog";
import { EverywhereDuplicatesDialog } from "./dialogs/EverywhereDuplicatesDialog";
import { samePlace, type FilesPlace } from "./model";

export function sourceUri(source: Source): string {
  const origin = source.origin;
  if (origin.type === "local") return origin.path;
  if (origin.type === "computer")
    return `computer://${origin.device_name}/${origin.root.replace(/^\/+/, "")}`;
  const account = origin.account.replace(/^(https?|ssh):\/\//, "").replace(/\/+$/, "");
  const root = origin.root.replace(/^\/+|\/+$/g, "");
  return root ? `${origin.service}://${account}/${root}` : `${origin.service}://${account}`;
}

function placeOf(source: Source): FilesPlace {
  return source.origin.type === "local"
    ? { kind: "disk", path: source.origin.path }
    : {
        kind: "source",
        source: source.id,
        name: source.name,
        path: "",
        writable: source.origin.type === "cloud" || source.origin.type === "computer",
      };
}

function iconOf(source: Source) {
  if (source.kind === "computer") return Laptop;
  if (source.kind === "bucket" || source.kind === "cloud_drive") return Cloud;
  if (source.kind === "network") return Network;
  return Folder;
}

const act = (work: Promise<unknown>, failed: string) =>
  void work.catch((cause: unknown) =>
    notify({ message: cause instanceof Error ? cause.message : failed, tone: "error" }),
  );

function SourceRow({
  source,
  all,
  current,
  onGo,
}: {
  source: Source;
  all: Source[];
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const [open, setOpen] = useState<"copies" | "duplicates" | "keep" | "sizes" | null>(null);
  const place = placeOf(source);
  const Icon = iconOf(source);
  const here =
    current !== null &&
    (samePlace(place, current) ||
      (current.kind === "source" && place.kind === "source" && current.source === place.source));
  const local = source.origin.type === "local";
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <NavRow current={here} onClick={() => onGo(place)}>
            <Icon aria-hidden="true" />
            <OverflowFadeText full className="min-w-0 flex-1">
              {source.name}
            </OverflowFadeText>
            {source.availability !== "live" ? (
              <Text size="meta" tone="muted">
                Offline
              </Text>
            ) : null}
          </NavRow>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <MenuCheckItem
            icon={FolderSearch}
            label="Search what's inside"
            checked={source.contents}
            onCheckedChange={(on) =>
              act(sourcesAPI.set(source.id, { contents: on }), "That couldn't be changed.")
            }
          />
          {local ? (
            <MenuCheckItem
              icon={History}
              label="Keep versions"
              checked={Boolean(source.versions)}
              onCheckedChange={(on) =>
                act(sourcesAPI.set(source.id, { versions: on }), "That couldn't be changed.")
              }
            />
          ) : null}
          {local ? (
            <MenuCheckItem
              icon={Share2}
              label="Show on my other computers"
              checked={source.shared}
              onCheckedChange={(on) =>
                act(sourcesAPI.set(source.id, { shared: on }), "That couldn't be changed.")
              }
            />
          ) : null}
          {local && source.shared ? (
            <MenuCheckItem
              icon={PencilLine}
              label="Let my other computers change this"
              checked={Boolean(source.peerWrites)}
              onCheckedChange={(on) =>
                act(sourcesAPI.set(source.id, { peerWrites: on }), "That couldn't be changed.")
              }
            />
          ) : null}
          <MenuItem
            icon={RefreshCw}
            label="Look again"
            onSelect={() => act(sourcesAPI.rescan(source.id), "It couldn't be looked at again.")}
          />
          <MenuSeparator />
          <MenuItem
            icon={Images}
            label="Photos and videos"
            onSelect={() =>
              onGo({
                kind: "source",
                source: source.id,
                name: `${source.name} photos and videos`,
                path: "",
                writable: false,
                photos: true,
              })
            }
          />
          <MenuItem icon={FolderSync} label="Keep a copy" onSelect={() => setOpen("keep")} />
          <MenuItem icon={ChartPie} label="Show sizes" onSelect={() => setOpen("sizes")} />
          <MenuItem icon={Copy} label="Check copies" onSelect={() => setOpen("copies")} />
          <MenuItem
            icon={Files}
            label="Find duplicates everywhere"
            onSelect={() => setOpen("duplicates")}
          />
          <MenuSeparator />
          <MenuItem
            icon={X}
            label="Remove from Files"
            onSelect={() => act(sourcesAPI.remove(source.id), "It couldn't be removed.")}
          />
        </ContextMenuContent>
      </ContextMenu>
      {open === "sizes" ? (
        <SizesDialog
          root={
            source.origin.type === "local"
              ? { kind: "disk", path: source.origin.path }
              : { kind: "source", source: source.id, name: source.name, path: "" }
          }
          onClose={() => setOpen(null)}
        />
      ) : null}
      {open === "keep" ? (
        <KeepCopyDialog source={source} sources={all} onClose={() => setOpen(null)} />
      ) : null}
      {open === "copies" ? <CopiesDialog source={source} onClose={() => setOpen(null)} /> : null}
      {open === "duplicates" ? (
        <EverywhereDuplicatesDialog sources={all} onClose={() => setOpen(null)} />
      ) : null}
    </>
  );
}

export function SourceSections({
  places,
  current,
  onGo,
  onAdd,
  section,
}: {
  places: SourcePlaces | null;
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
  onAdd(): void;
  section(id: string, title: string, rows: ReactNode, add?: () => void): ReactNode;
}) {
  const sources = places?.sources ?? [];
  const locations = sources.filter((source) => source.origin.type === "local");
  const clouds = sources.filter((source) => source.origin.type === "cloud");
  const computers = sources.filter((source) => source.origin.type === "computer");
  const rows = (list: Source[]) => (
    <NavList>
      {list.map((source) => (
        <SourceRow key={source.id} source={source} all={sources} current={current} onGo={onGo} />
      ))}
    </NavList>
  );
  return (
    <>
      {section("locations", "Locations", rows(locations), onAdd)}
      {clouds.length ? section("cloud", "Cloud", rows(clouds)) : null}
      {computers.length ? section("computers", "Computers", rows(computers)) : null}
    </>
  );
}

export const addLocationAction = (onAdd: () => void) => ({
  label: "Add location",
  icon: Plus,
  onSelect: onAdd,
});
