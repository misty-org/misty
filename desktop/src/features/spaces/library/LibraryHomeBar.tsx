import { useMemo } from "react";
import {
  ArrowDownAZ,
  ArrowDownWideNarrow,
  CalendarClock,
  FileSearch,
  FolderSync,
  Info,
  Layers,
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
  MenuTrigger,
  Separator,
  ToolbarDivider,
} from "@misty/ui";
import {
  ARTIFACT_VISUAL_LABELS,
  type ArtifactVisualKind,
} from "@/features/spaces/artifacts/artifact_kinds";
import { LibraryZipButton } from "@/features/spaces/artifacts/LibraryZipButton";
import { openDocumentSearchDialog } from "./DocumentSearchDialog";
import { NewAnything } from "./LibraryMenus";
import { useLibrary } from "./LibraryProvider";
import { ALL, type HomeView, type Show } from "./library_home_view";
import { kindOf } from "./library_shelf";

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
  const kindOptions = useMemo(
    () => [...new Set(shelf.items.map((item) => kindOf(item)))] as ArtifactVisualKind[],
    [shelf.items],
  );
  const search = (
    <>
      <CollectionSearch
        aria-label="Search the library"
        placeholder="Search the library"
        containerClassName="min-w-0 max-w-80 flex-1"
        value={home.query}
        onChange={(event) => home.setQuery(event.target.value.slice(0, 2048))}
        onClear={() => home.setQuery("")}
      />
      <IconButton label="Search inside documents" onClick={() => openDocumentSearchDialog(spaceId)}>
        <FileSearch />
      </IconButton>
    </>
  );
  return (
    <div className="@container/library-bar flex min-w-0 flex-col">
      <FramedBar
        aria-label="Library"
        start={
          <div className="hidden min-w-0 flex-1 items-center gap-1 @[640px]/library-bar:flex">
            {search}
          </div>
        }
      >
        {canWrite ? (
          <>
            <IconButton
              label="Mirror documents to workspace folder"
              disabled={!loaded}
              onClick={() => openDiskMirror()}
            >
              <FolderSync />
            </IconButton>
            <IconButton
              label={uploading ? "Uploading files" : "Upload files"}
              disabled={uploading || !loaded}
              onClick={() => upload({ shared: false })}
            >
              <Upload />
            </IconButton>
          </>
        ) : null}
        <LibraryZipButton
          space={spaceId}
          files={shelf.items.filter((item) => kindOf(item) !== "page" && !item.notebook)}
        />
        <CollectionFilterMenu
          label="Filter library"
          active={filtered}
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
          onChange={(next) => {
            home.setOrder(next);
            home.setDirection("asc");
          }}
          direction={home.direction}
          onDirectionChange={home.setDirection}
        />
        <ToolbarDivider />
        <CollectionViewToggle value={home.view} onChange={home.setView} />
        <ToolbarDivider />
        <IconButton
          label={home.detailsShown ? "Hide details" : "Show details"}
          aria-pressed={home.detailsShown}
          onClick={() => home.setDetailsShown(!home.detailsShown)}
        >
          <Info />
        </IconButton>
        {canWrite ? (
          <DropdownMenu>
            <MenuTrigger variant="primary" icon={Plus} label="New" />
            <DropdownMenuContent align="end">
              <NewAnything shared={false} />
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </FramedBar>
      <div className="@[640px]/library-bar:hidden">
        <Separator />
        <FramedBar size="tools" start={search} />
      </div>
    </div>
  );
}
