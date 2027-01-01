import { useMemo } from "react";
import {
  ArrowDownAZ,
  ArrowDownWideNarrow,
  CalendarClock,
  FileArchive,
  FileSearch,
  FolderInput,
  FolderSync,
  Info,
  Layers,
  MoreHorizontal,
  Plus,
  Upload,
} from "lucide-react";
import {
  CollectionFilterMenu,
  CollectionSearch,
  CollectionSortMenu,
  CollectionViewToggle,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  Separator,
  ToolbarDivider,
} from "@misty-ui/desktop";
import { openMigrationModal } from "@features/account/migrations";
import {
  ARTIFACT_VISUAL_LABELS,
  type ArtifactVisualKind,
} from "@features/spaces/artifacts/artifactKinds";
import { useLibraryZipExport } from "@features/spaces/artifacts/LibraryZipButton";
import { openDocumentSearchDialog } from "./DocumentSearchDialog";
import { NewAnything } from "./LibraryMenus";
import { useLibrary } from "./LibraryProvider";
import { ALL, type HomeView, type Show } from "./libraryHomeView";
import { kindOf } from "./libraryShelf";

const sortOptions = [
  {
    value: "updated",
    label: "Last updated",
    icon: CalendarClock,
    directions: ["Newest first", "Oldest first"],
  },
  { value: "name", label: "Name", icon: ArrowDownAZ, directions: ["A to Z", "Z to A"] },
  { value: "type", label: "Type", icon: Layers, directions: ["A to Z", "Z to A"] },
  {
    value: "size",
    label: "Size",
    icon: ArrowDownWideNarrow,
    directions: ["Largest first", "Smallest first"],
  },
] as const;

export function LibraryHomeBar({ home }: { home: HomeView }) {
  const { spaceId, shelf, loaded, canWrite, upload, uploading, openDiskMirror } = useLibrary();
  const filtered = home.show !== ALL || home.kindFilter.length > 0 || home.updated !== ALL;
  const hasItems = loaded && shelf.items.length > 0;
  const detailsActive = hasItems && home.detailsShown;
  const kindOptions = useMemo(
    () => [...new Set(shelf.items.map((item) => kindOf(item)))] as ArtifactVisualKind[],
    [shelf.items],
  );
  const zipFiles = useMemo(
    () => shelf.items.filter((item) => kindOf(item) !== "page" && !item.notebook),
    [shelf.items],
  );
  const zip = useLibraryZipExport({ space: spaceId, files: zipFiles });
  const search = (
    <CollectionSearch
      aria-label="Search the library"
      placeholder="Search the library"
      disabled={!loaded}
      containerClassName="min-w-0 max-w-80 flex-1"
      value={home.query}
      onChange={(event) => home.setQuery(event.target.value.slice(0, 2048))}
      onClear={() => home.setQuery("")}
    />
  );
  return (
    <div
      ref={(node) => {
        zip.anchorRef.current = node;
      }}
      className="@container/library-bar flex min-w-0 flex-col"
    >
      <FramedBar
        aria-label="Library"
        start={
          <div className="hidden min-w-0 flex-1 items-center @lg/library-bar:flex">{search}</div>
        }
      >
        <CollectionFilterMenu
          label="Filter library"
          active={filtered}
          disabled={!loaded}
          onReset={() => {
            home.setShow(ALL);
            home.setKindFilter([]);
            home.setUpdated(ALL);
          }}
          groups={[
            {
              label: "Type",
              value: ALL,
              picked: home.kindFilter,
              defaultValue: ALL,
              onChange: () => home.setKindFilter([]),
              onToggle: (kind, on) =>
                home.setKindFilter(
                  kind === ALL
                    ? []
                    : on
                      ? [...home.kindFilter, kind]
                      : home.kindFilter.filter((k) => k !== kind),
                ),
              options: [
                { value: ALL, label: "All types" },
                ...kindOptions.map((k) => ({
                  value: k,
                  label: ARTIFACT_VISUAL_LABELS[k],
                })),
              ],
            },
            {
              label: "Who can see it",
              value: home.show,
              defaultValue: ALL,
              onChange: (show) => home.setShow(show as Show),
              options: [
                { value: ALL, label: "Everything" },
                { value: "private", label: "Private" },
                { value: "shared", label: "Shared" },
              ],
            },
            {
              label: "Updated",
              value: home.updated,
              defaultValue: ALL,
              onChange: home.setUpdated,
              options: [
                { value: ALL, label: "Any time" },
                { value: "today", label: "Today" },
                { value: "week", label: "Last 7 days" },
                { value: "month", label: "Last 30 days" },
              ],
            },
          ]}
        />
        <CollectionSortMenu
          value={home.order}
          options={sortOptions}
          disabled={!loaded}
          onChange={(next) => {
            home.setOrder(next);
            home.setDirection("asc");
          }}
          direction={home.direction}
          onDirectionChange={home.setDirection}
        />
        <ToolbarDivider />
        <CollectionViewToggle value={home.view} onChange={home.setView} disabled={!loaded} />
        <ToolbarDivider />
        <IconButton
          label={detailsActive ? "Hide details" : "Show details"}
          aria-pressed={detailsActive}
          disabled={!hasItems}
          onClick={() => home.setDetailsShown(!home.detailsShown)}
        >
          <Info />
        </IconButton>
        <DropdownMenu>
          <MenuTrigger iconOnly icon={MoreHorizontal} label="More library actions" />
          <DropdownMenuContent align="end">
            <MenuItem
              icon={FileSearch}
              label="Search inside documents"
              disabled={!loaded}
              onSelect={() => openDocumentSearchDialog(spaceId)}
            />
            {canWrite || zip.ready ? <MenuSeparator /> : null}
            {canWrite ? (
              <>
                <MenuItem
                  icon={Upload}
                  label="Upload files"
                  disabled={uploading || !loaded}
                  onSelect={() => upload({ shared: false })}
                />
                <MenuItem
                  icon={FolderSync}
                  label="Mirror to workspace folder"
                  disabled={!loaded}
                  onSelect={() => openDiskMirror()}
                />
              </>
            ) : null}
            {zip.ready ? (
              <MenuItem icon={FileArchive} label="Download files as ZIP" onSelect={zip.open} />
            ) : null}
            {canWrite ? (
              <>
                <MenuSeparator />
                <MenuItem
                  icon={FolderInput}
                  label="Import notes"
                  onSelect={() => openMigrationModal("library")}
                />
              </>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
        {canWrite ? (
          <DropdownMenu>
            <MenuTrigger variant="primary" icon={Plus} label="New" disabled={!loaded} />
            <DropdownMenuContent align="end">
              <NewAnything shared={false} />
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </FramedBar>
      <div className="@lg/library-bar:hidden">
        <Separator />
        <FramedBar size="tools" start={search} />
      </div>
      {zip.dialog}
    </div>
  );
}
