// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { platform } from "@/shared/platform/os";
import {
  Clock,
  ChartPie,
  Download,
  Eject,
  FileText,
  Film,
  MapPinned,
  Plus,
  Gauge,
  HardDrive,
  House,
  Monitor,
  MonitorDown,
  Network,
  Star,
  Trash2,
  Usb,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  ListRowSkeleton,
  MenuItem,
  MenuSeparator,
  Meter,
  notify,
  NavList,
  NavRow,
  OverflowFadeText,
  SectionHeading,
  Text,
  useCollectionDropPlaces,
} from "@misty/ui";
import { folderName, useProjectFolders } from "@/features/agents";
import {
  disk,
  type Drive,
  type FinderTag,
  type FreeSpace,
  type Places,
  type SourcePlaces,
} from "@/features/files";
import { SizesDialog } from "./dialogs/SizesDialog";
import { SpeedDialog } from "./dialogs/SpeedDialog";
import { formatBytes } from "./format";
import { samePlace, type FilesPlace } from "./model";
import { refreshPlaces } from "./use_files_places";
import { addLocationAction, SourceSections } from "./SourceRows";
import { AlbumRows } from "./AlbumRows";
import { PlaceRow, TagRow } from "./SidebarRows";
import { useAlbums } from "./use_albums";
import { PeopleRows, usePeopleShown } from "./PeopleRows";

function Section({
  id,
  title,
  folded,
  onFold,
  action,
  children,
}: {
  id: string;
  title: string;
  folded: readonly string[];
  onFold(section: string, fold: boolean): void;
  action?: { label: string; icon?: LucideIcon; onSelect(): void };
  children: ReactNode;
}) {
  const open = !folded.includes(id);
  return (
    <section className="grid gap-1">
      <SectionHeading
        as="h3"
        strong
        title={title}
        action={action}
        open={open}
        onOpenChange={(next) => onFold(id, !next)}
        controls={`files-${id}`}
      />
      {open ? <div id={`files-${id}`}>{children}</div> : null}
    </section>
  );
}

function useRoomOn(path: string) {
  const [room, setRoom] = useState<FreeSpace | null>(null);
  useEffect(() => {
    let live = true;
    void disk.freeSpace(path).then(
      (space) => live && setRoom(space),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [path]);
  return room;
}

function DeviceRow({
  drive,
  current,
  macos,
  onGo,
}: {
  drive: Drive & { network?: boolean };
  current: FilesPlace | null;
  macos: boolean;
  onGo(place: FilesPlace): void;
}) {
  const room = useRoomOn(drive.path);
  const Icon = drive.network ? Network : drive.removable ? Usb : HardDrive;
  const used = room ? Math.max(0, room.total - room.free) : 0;
  const here =
    current?.kind === "disk" &&
    (current.path === drive.path || current.path.startsWith(`${drive.path.replace(/\/$/, "")}/`));
  const [open, setOpen] = useState<"speed" | "sizes" | null>(null);
  const eject = () =>
    void disk.eject(drive.path).then(
      () => refreshPlaces(),
      (cause: unknown) =>
        notify({
          message: cause instanceof Error ? cause.message : `${drive.name} couldn't be ejected.`,
          tone: "error",
        }),
    );
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <NavRow
            tall
            current={here}
            onClick={() => onGo({ kind: "disk", path: drive.path })}
            data-collection-place={JSON.stringify({ kind: "disk", path: drive.path })}
          >
            <Icon aria-hidden="true" />
            <span className="flex min-w-0 flex-1 flex-col gap-1">
              <OverflowFadeText full>{drive.name}</OverflowFadeText>
              {room && room.total > 0 ? (
                <>
                  <Text size="meta" tone="muted">
                    {`${formatBytes(used)} of ${formatBytes(room.total)} used`}
                  </Text>
                  <Meter label={`${drive.name} used`} share={used / room.total} />
                </>
              ) : null}
            </span>
          </NavRow>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <MenuItem icon={ChartPie} label="Show sizes" onSelect={() => setOpen("sizes")} />
          <MenuItem icon={Gauge} label="Speed test" onSelect={() => setOpen("speed")} />
          {(macos && (drive.removable || drive.network)) ||
          (platform() === "windows" && drive.removable) ? (
            <>
              <MenuSeparator />
              <MenuItem icon={Eject} label="Eject" onSelect={eject} />
            </>
          ) : null}
        </ContextMenuContent>
      </ContextMenu>
      {open === "speed" ? (
        <SpeedDialog path={drive.path} name={drive.name} onClose={() => setOpen(null)} />
      ) : null}
      {open === "sizes" ? (
        <SizesDialog root={{ kind: "disk", path: drive.path }} onClose={() => setOpen(null)} />
      ) : null}
    </>
  );
}

function ProjectRows({
  current,
  onGo,
}: {
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const projects = useProjectFolders();
  if (projects === null) return <ListRowSkeleton label="Projects" rows={3} />;
  return (
    <NavList>
      {projects.map((project) => (
        <PlaceRow
          key={project.path}
          place={{ kind: "project", root: project.path, path: project.path }}
          current={current}
          here={current?.kind === "project" && current.root === project.path}
          label={folderName(project.path)}
          onGo={onGo}
        />
      ))}
    </NavList>
  );
}

export function FilesSidebar({
  current,
  granted,
  places,
  tags,
  macos,
  folded,
  onFold,
  onGo,
  drop,
  sourcePlaces,
  onAddLocation,
}: {
  current: FilesPlace | null;
  granted: boolean;
  places: Places | null;
  sourcePlaces: SourcePlaces | null;
  onAddLocation(): void;
  tags: FinderTag[];
  macos: boolean;
  folded: readonly string[];
  onFold(section: string, fold: boolean): void;
  onGo(place: FilesPlace): void;
  drop?: {
    canDrop(place: FilesPlace, ids: ReadonlyArray<string>, copy: boolean): boolean;
    onDrop(place: FilesPlace, ids: ReadonlyArray<string>, copy: boolean): void;
  };
}) {
  const navRef = useRef<HTMLElement>(null);
  const placeOf = (key: string) => JSON.parse(key) as FilesPlace;
  useCollectionDropPlaces(navRef, {
    canDrop: (key, ids, copy) => Boolean(drop?.canDrop(placeOf(key), ids, copy)),
    onDrop: (key, ids, copy) => drop?.onDrop(placeOf(key), ids, copy),
    onDwell: (key) => {
      const place = placeOf(key);
      if (drop && !(current && samePlace(place, current))) onGo(place);
    },
  });
  const fixed: [string | undefined, string, LucideIcon][] = places
    ? [
        [places.home, "Home", House],
        [places.desktop, "Desktop", Monitor],
        [places.documents, "Documents", FileText],
        [places.downloads, "Downloads", Download],
      ]
    : [];
  const listed = new Set(places?.drives.map((drive) => drive.path) ?? []);
  const shares = (sourcePlaces?.volumes ?? [])
    .filter((volume) => volume.kind === "network" && !listed.has(volume.mount))
    .map((volume) => ({ name: volume.name, path: volume.mount, removable: false, network: true }));
  const drives = [...(places?.drives ?? []), ...shares];
  const people = usePeopleShown();
  const sectionProps = { folded, onFold };

  return (
    <nav ref={navRef} aria-label="Places" className="grid content-start gap-3">
      {granted ? (
        <Section id="quick" title="Quick Access" {...sectionProps}>
          <NavList>
            {fixed.map(([path, label, icon]) =>
              path ? (
                <PlaceRow
                  key={label}
                  place={{ kind: "disk", path }}
                  current={current}
                  icon={icon}
                  label={label}
                  onGo={onGo}
                />
              ) : null,
            )}
            <PlaceRow
              place={{ kind: "recent" }}
              current={current}
              icon={Clock}
              label="Recent"
              onGo={onGo}
            />
            <PlaceRow
              place={{ kind: "starred" }}
              current={current}
              icon={Star}
              label="Starred"
              onGo={onGo}
            />
            <PlaceRow
              place={{ kind: "screenshots" }}
              current={current}
              icon={MonitorDown}
              label="Screenshots"
              onGo={onGo}
            />
            <PlaceRow
              place={{ kind: "videos" }}
              current={current}
              icon={Film}
              label="Videos"
              onGo={onGo}
            />
            <PlaceRow
              place={{ kind: "map" }}
              current={current}
              icon={MapPinned}
              label="Map"
              onGo={onGo}
            />
            <PlaceRow
              place={{ kind: "trash" }}
              current={current}
              icon={Trash2}
              label="Trash"
              onGo={onGo}
            />
          </NavList>
        </Section>
      ) : (
        <Section id="projects" title="Projects" {...sectionProps}>
          <ProjectRows current={current} onGo={onGo} />
        </Section>
      )}
      {granted && macos && tags.length ? (
        <Section id="tags" title="Tags" {...sectionProps}>
          <NavList>
            {tags.map((tag) => (
              <TagRow key={tag.name} tag={tag} current={current} onGo={onGo} />
            ))}
          </NavList>
        </Section>
      ) : null}
      {granted ? (
        <Section
          id="albums"
          title="Albums"
          action={{
            label: "New album",
            icon: Plus,
            onSelect: () => useAlbums.getState().startNew(),
          }}
          {...sectionProps}
        >
          <AlbumRows current={current} onGo={onGo} />
        </Section>
      ) : null}
      {granted && people.length ? (
        <Section id="people" title="People" {...sectionProps}>
          <PeopleRows current={current} onGo={onGo} />
        </Section>
      ) : null}
      {granted && drives.length ? (
        <Section id="devices" title="Devices" {...sectionProps}>
          <NavList>
            {drives.map((drive) => (
              <DeviceRow
                key={drive.path}
                drive={drive}
                current={current}
                macos={macos}
                onGo={onGo}
              />
            ))}
          </NavList>
        </Section>
      ) : null}
      {granted ? (
        <SourceSections
          places={sourcePlaces}
          current={current}
          onGo={onGo}
          onAdd={onAddLocation}
          section={(id, title, rows, add) => (
            <Section
              key={id}
              id={id}
              title={title}
              action={add ? addLocationAction(add) : undefined}
              {...sectionProps}
            >
              {rows}
            </Section>
          )}
        />
      ) : null}
    </nav>
  );
}
