// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { platform } from "@/shared/platform/os";
import {
  ChartPie,
  Eject,
  Plus,
  Gauge,
  HardDrive,
  Network,
  Usb,
  type LucideIcon,
  FolderPlus,
  Pin as PinIcon,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  MenuItem,
  MenuSeparator,
  Meter,
  notify,
  NavList,
  NavRow,
  OverflowFadeText,
  SectionHeading,
  Text,
  type SectionHeadingAction,
  useCollectionDropPlaces,
} from "@misty/ui";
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
import { SourceSections } from "./SourceRows";
import { AlbumRows } from "./AlbumRows";
import { ComputerRows } from "./ComputerRows";
import { goPress, type GoTo } from "./new_tab_press";
import { PinRows } from "./PinRows";
import { pickPin } from "./pins";
import { homeIcons, listIcons } from "./PlaceIcon";
import { NewTabItem, PlaceRow, RowWithMenu, TagRow } from "./SidebarRows";
import { refreshUnder } from "./store/listing_cache";
import { useAlbums } from "./use_albums";
import { useOtherComputers } from "./use_computers";

/** The pins as a place to drop folders on; every other place's key is JSON. */
const PINS = "pins";

function Section({
  id,
  title,
  folded,
  onFold,
  action,
  dropKey,
  children,
}: {
  id: string;
  title: string;
  folded: readonly string[];
  onFold(section: string, fold: boolean): void;
  action?: SectionHeadingAction;
  /** Marks the whole section as one place that takes a drag. */
  dropKey?: string;
  children: ReactNode;
}) {
  const open = !folded.includes(id);
  return (
    <section className="grid gap-1" data-collection-place={dropKey}>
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
  onGo: GoTo;
}) {
  const place: FilesPlace = { kind: "disk", path: drive.path };
  const room = useRoomOn(drive.path);
  const Icon = drive.network ? Network : drive.removable ? Usb : HardDrive;
  const used = room ? Math.max(0, room.total - room.free) : 0;
  const here =
    current?.kind === "disk" &&
    (current.path === drive.path || current.path.startsWith(`${drive.path.replace(/\/$/, "")}/`));
  const [open, setOpen] = useState<"speed" | "sizes" | null>(null);
  const eject = () =>
    void disk.eject(drive.path).then(
      () => {
        refreshPlaces();
        refreshUnder(drive.path);
      },
      (cause: unknown) =>
        notify({
          message: cause instanceof Error ? cause.message : `${drive.name} couldn't be ejected.`,
          tone: "error",
        }),
    );
  return (
    <>
      <RowWithMenu
        label={`Actions for ${drive.name}`}
        menu={() => (
          <>
            <NewTabItem place={place} onGo={onGo} />
            <MenuSeparator />
            <MenuItem icon={ChartPie} label="Show sizes" onSelect={() => setOpen("sizes")} />
            <MenuItem icon={Gauge} label="Speed test" onSelect={() => setOpen("speed")} />
            {(macos && (drive.removable || drive.network)) ||
            (platform() === "windows" && drive.removable) ? (
              <>
                <MenuSeparator />
                <MenuItem icon={Eject} label="Eject" onSelect={eject} />
              </>
            ) : null}
          </>
        )}
      >
        <NavRow
          tall
          current={here}
          {...goPress(place, onGo)}
          data-collection-place={JSON.stringify(place)}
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
      </RowWithMenu>
      {open === "speed" ? (
        <SpeedDialog path={drive.path} name={drive.name} onClose={() => setOpen(null)} />
      ) : null}
      {open === "sizes" ? (
        <SizesDialog root={{ kind: "disk", path: drive.path }} onClose={() => setOpen(null)} />
      ) : null}
    </>
  );
}

export function FilesSidebar({
  current,
  places,
  tags,
  macos,
  folded,
  onFold,
  onGo,
  drop,
  pin,
  sourcePlaces,
  onAddLocation,
}: {
  current: FilesPlace | null;
  places: Places | null;
  sourcePlaces: SourcePlaces | null;
  onAddLocation(): void;
  tags: FinderTag[];
  macos: boolean;
  folded: readonly string[];
  onFold(section: string, fold: boolean): void;
  onGo: GoTo;
  drop?: {
    canDrop(place: FilesPlace, ids: ReadonlyArray<string>, copy: boolean): boolean;
    onDrop(place: FilesPlace, ids: ReadonlyArray<string>, copy: boolean): void;
  };
  /** Pins the folders dragged onto the locations. */
  pin?: {
    canDrop(ids: ReadonlyArray<string>): boolean;
    onDrop(ids: ReadonlyArray<string>): void;
  };
}) {
  const navRef = useRef<HTMLElement>(null);
  const placeOf = (key: string) => JSON.parse(key) as FilesPlace;
  useCollectionDropPlaces(navRef, {
    canDrop: (key, ids, copy) =>
      Boolean(key === PINS ? pin?.canDrop(ids) : drop?.canDrop(placeOf(key), ids, copy)),
    onDrop: (key, ids, copy) =>
      key === PINS ? pin?.onDrop(ids) : drop?.onDrop(placeOf(key), ids, copy),
    onDwell: (key) => {
      if (key === PINS) return;
      const place = placeOf(key);
      if (drop && !(current && samePlace(place, current))) onGo(place);
    },
  });
  const fixed: [string | undefined, string, LucideIcon][] = places
    ? [
        [places.home, "Home", homeIcons.home],
        [places.desktop, "Desktop", homeIcons.desktop],
        [places.documents, "Documents", homeIcons.documents],
        [places.downloads, "Downloads", homeIcons.downloads],
      ]
    : [];
  const listed = new Set(places?.drives.map((drive) => drive.path) ?? []);
  const shares = (sourcePlaces?.volumes ?? [])
    .filter((volume) => volume.kind === "network" && !listed.has(volume.mount))
    .map((volume) => ({ name: volume.name, path: volume.mount, removable: false, network: true }));
  const drives = [...(places?.drives ?? []), ...shares];
  const sectionProps = { folded, onFold };
  const computers = useOtherComputers();

  return (
    <nav ref={navRef} aria-label="Places" className="grid content-start gap-3">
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
            icon={listIcons.recent}
            label="Recent"
            onGo={onGo}
          />
          <PlaceRow
            place={{ kind: "starred" }}
            current={current}
            icon={listIcons.starred}
            label="Starred"
            onGo={onGo}
          />
          <PlaceRow
            place={{ kind: "screenshots" }}
            current={current}
            icon={listIcons.screenshots}
            label="Screenshots"
            onGo={onGo}
          />
          <PlaceRow
            place={{ kind: "videos" }}
            current={current}
            icon={listIcons.videos}
            label="Videos"
            onGo={onGo}
          />
          <PlaceRow
            place={{ kind: "map" }}
            current={current}
            icon={listIcons.map}
            label="Map"
            onGo={onGo}
          />
          <PlaceRow
            place={{ kind: "trash" }}
            current={current}
            icon={listIcons.trash}
            label="Trash"
            onGo={onGo}
          />
        </NavList>
      </Section>
      {macos && tags.length ? (
        <Section id="tags" title="Tags" {...sectionProps}>
          <NavList>
            {tags.map((tag) => (
              <TagRow key={tag.name} tag={tag} current={current} onGo={onGo} />
            ))}
          </NavList>
        </Section>
      ) : null}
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
      {drives.length ? (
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
      {computers.length ? (
        <Section id="computers" title="Other computers" {...sectionProps}>
          <ComputerRows computers={computers} current={current} onGo={onGo} />
        </Section>
      ) : null}
      <SourceSections
        places={sourcePlaces}
        current={current}
        onGo={onGo}
        onAdd={onAddLocation}
        section={(id, title, rows) =>
          id === "locations" ? (
            <Section
              key={id}
              id={id}
              title={title}
              dropKey={PINS}
              action={{
                label: "Add to locations",
                icon: Plus,
                menu: (
                  <>
                    <MenuItem icon={PinIcon} label="Pin a folder" onSelect={() => void pickPin()} />
                    <MenuItem icon={FolderPlus} label="Add location" onSelect={onAddLocation} />
                  </>
                ),
              }}
              {...sectionProps}
            >
              <PinRows places={sourcePlaces} current={current} onGo={onGo} />
            </Section>
          ) : (
            <Section key={id} id={id} title={title} {...sectionProps}>
              {rows}
            </Section>
          )
        }
      />
    </nav>
  );
}
