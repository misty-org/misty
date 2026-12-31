import {
  ChartPie,
  Copy,
  Files,
  FolderSearch,
  FolderSync,
  FolderX,
  History,
  Images,
  RefreshCw,
  X,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  NavList,
  NavRow,
  notify,
  OverflowFadeText,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { sourcesAPI, type Source, type SourcePlaces } from "@/features/file-access";
import { CopiesDialog } from "@/features/file-manager/dialogs/CopiesDialog";
import { KeepCopyDialog } from "@/features/file-manager/dialogs/KeepCopyDialog";
import { LeftOutDialog } from "@/features/file-manager/dialogs/LeftOutDialog";
import { SizesDialog } from "@/features/file-manager/dialogs/SizesDialog";
import { EverywhereDuplicatesDialog } from "@/features/file-manager/dialogs/EverywhereDuplicatesDialog";
import { messageOf } from "@/features/file-manager/format";
import { useLeftOut, useLoadLeftOut } from "@/features/file-manager/views/leftOut";
import { samePlace, type FilesPlace } from "@/features/file-manager/model";
import { goPress, type GoTo } from "@/features/file-manager/tabs/newTabPress";
import { sourceIcon } from "./PlaceIcon";
import { NewTabItem, RowWithMenu } from "./SidebarRows";
import { removalOf } from "@/features/file-manager/settings/storageServices";

function placeOf(source: Source): FilesPlace {
  return source.origin.type === "local"
    ? { kind: "disk", path: source.origin.path }
    : {
        kind: "source",
        source: source.id,
        name: source.name,
        path: "",
        writable: true,
      };
}

const act = (work: Promise<unknown>, failed: string) =>
  void work.catch((cause: unknown) => notify({ message: messageOf(cause, failed), tone: "error" }));

function SourceRow({
  source,
  all,
  current,
  onGo,
}: {
  source: Source;
  all: Source[];
  current: FilesPlace | null;
  onGo: GoTo;
}) {
  const [open, setOpen] = useState<"copies" | "duplicates" | "keep" | "sizes" | "left-out" | null>(
    null,
  );
  const leftOut = useLeftOut(source);
  const { confirm, dialog } = useConfirmDelete();
  const place = placeOf(source);
  const Icon = sourceIcon(source);
  const here =
    current !== null &&
    (samePlace(place, current) ||
      (current.kind === "source" && place.kind === "source" && current.source === place.source));
  const local = source.origin.type === "local";
  return (
    <>
      <RowWithMenu
        label={`Actions for ${source.name}`}
        menu={() => (
          <>
            <NewTabItem place={place} onGo={onGo} />
            <MenuSeparator />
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
            <MenuItem
              icon={RefreshCw}
              label="Look again"
              onSelect={() => act(sourcesAPI.rescan(source.id), "It couldn't be looked at again.")}
            />
            {leftOut.length ? (
              <MenuItem
                icon={FolderX}
                label="Show folders not listed"
                onSelect={() => setOpen("left-out")}
              />
            ) : null}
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
              onSelect={() =>
                void confirm({
                  ...removalOf(source),
                  onConfirm: () => sourcesAPI.remove(source.id),
                })
              }
            />
          </>
        )}
      >
        <NavRow
          current={here}
          {...goPress(place, onGo)}
          data-collection-place={JSON.stringify(place)}
        >
          <Icon aria-hidden="true" />
          <OverflowFadeText full className="min-w-0 flex-1">
            {source.name}
          </OverflowFadeText>
          {source.availability !== "live" ? (
            <Text size="meta" tone="muted">
              Offline
            </Text>
          ) : leftOut.length ? (
            <Text size="meta" tone="muted">
              Partly listed
            </Text>
          ) : null}
        </NavRow>
      </RowWithMenu>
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
      {open === "left-out" ? (
        <LeftOutDialog source={source} folders={leftOut} onClose={() => setOpen(null)} />
      ) : null}
      {open === "copies" ? <CopiesDialog source={source} onClose={() => setOpen(null)} /> : null}
      {open === "duplicates" ? (
        <EverywhereDuplicatesDialog sources={all} onClose={() => setOpen(null)} />
      ) : null}
      {dialog}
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
  onGo: GoTo;
  onAdd(): void;
  section(id: string, title: string, rows: ReactNode, add?: () => void): ReactNode;
}) {
  useLoadLeftOut();
  const sources = places?.sources ?? [];
  const locations = sources.filter((source) => source.origin.type === "local");
  const clouds = sources.filter((source) => source.origin.type === "cloud");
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
    </>
  );
}
