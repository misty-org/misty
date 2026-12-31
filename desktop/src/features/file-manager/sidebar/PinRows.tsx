import {
  ArrowDown,
  ArrowUp,
  ChartPie,
  Copy,
  Files,
  FolderSearch,
  FolderSync,
  FolderX,
  History,
  Images,
  Pencil,
  PinOff,
  RefreshCw,
} from "lucide-react";
import { useState } from "react";
import {
  ConfirmDeleteDialog,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  NavList,
  NavRow,
  notify,
  OverflowFadeText,
  RenameItemDialog,
  Text,
  usePointerReorder,
} from "@misty-ui/desktop";
import { sourcesAPI, type SourcePlaces } from "@/features/file-access";
import { CopiesDialog } from "@/features/file-manager/dialogs/CopiesDialog";
import { EverywhereDuplicatesDialog } from "@/features/file-manager/dialogs/EverywhereDuplicatesDialog";
import { KeepCopyDialog } from "@/features/file-manager/dialogs/KeepCopyDialog";
import { LeftOutDialog } from "@/features/file-manager/dialogs/LeftOutDialog";
import { SizesDialog } from "@/features/file-manager/dialogs/SizesDialog";
import { messageOf } from "@/features/file-manager/format";
import { useLeftOut } from "@/features/file-manager/views/leftOut";
import { samePlace, type FilesPlace } from "@/features/file-manager/model";
import { goPress, type GoTo } from "@/features/file-manager/tabs/newTabPress";
import {
  askUnpin,
  movePin,
  stepPin,
  useGonePins,
  usePins,
  useUnpinning,
  type Pin,
  type PinState,
} from "./pins";
import { sourceIcon } from "./PlaceIcon";
import { NewTabItem, RowWithMenu } from "./SidebarRows";

const act = (work: Promise<unknown>, failed: string) =>
  void work.catch((cause: unknown) => notify({ message: messageOf(cause, failed), tone: "error" }));

function PinRow({
  pin,
  pins,
  places,
  gone,
  current,
  onGo,
}: {
  pin: Pin;
  pins: Pin[];
  places: SourcePlaces | null;
  gone?: PinState;
  current: FilesPlace | null;
  onGo: GoTo;
}) {
  const [open, setOpen] = useState<
    "rename" | "copies" | "duplicates" | "keep" | "sizes" | "left-out" | null
  >(null);
  const close = () => setOpen(null);
  const leftOut = useLeftOut(pin);
  const all = places?.sources ?? [];
  const place = { kind: "disk" as const, path: pin.origin.path };
  const Icon = sourceIcon(pin);
  const at = pins.indexOf(pin);
  const status =
    gone ??
    (pin.availability !== "live" ? "Offline" : leftOut.length ? "Partly listed" : undefined);
  return (
    <div data-reorder-item={pin.id}>
      <RowWithMenu
        label={`Actions for ${pin.name}`}
        menu={() => (
          <>
            <NewTabItem place={place} onGo={onGo} />
            <MenuSeparator />
            <MenuItem icon={Pencil} label="Rename pin" onSelect={() => setOpen("rename")} />
            {at > 0 ? (
              <MenuItem icon={ArrowUp} label="Move up" onSelect={() => stepPin(pins, pin.id, -1)} />
            ) : null}
            {at < pins.length - 1 ? (
              <MenuItem
                icon={ArrowDown}
                label="Move down"
                onSelect={() => stepPin(pins, pin.id, 1)}
              />
            ) : null}
            <MenuSeparator />
            <MenuCheckItem
              icon={FolderSearch}
              label="Search what's inside"
              checked={pin.contents}
              onCheckedChange={(on) =>
                act(sourcesAPI.set(pin.id, { contents: on }), "That couldn't be changed.")
              }
            />
            <MenuCheckItem
              icon={History}
              label="Keep versions"
              checked={Boolean(pin.versions)}
              onCheckedChange={(on) =>
                act(sourcesAPI.set(pin.id, { versions: on }), "That couldn't be changed.")
              }
            />
            <MenuItem
              icon={RefreshCw}
              label="Look again"
              onSelect={() => act(sourcesAPI.rescan(pin.id), "It couldn't be looked at again.")}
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
                  source: pin.id,
                  name: `${pin.name} photos and videos`,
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
            <MenuItem icon={PinOff} label="Unpin" onSelect={() => askUnpin(pin)} />
          </>
        )}
      >
        <NavRow
          current={current !== null && samePlace(place, current)}
          {...goPress(place, onGo)}
          data-reorder-handle=""
          aria-keyshortcuts="Alt+Shift+ArrowUp Alt+Shift+ArrowDown"
        >
          <Icon aria-hidden="true" />
          <OverflowFadeText full className="min-w-0 flex-1">
            {pin.name}
          </OverflowFadeText>
          {status ? (
            <Text size="meta" tone="muted">
              {status}
            </Text>
          ) : null}
        </NavRow>
      </RowWithMenu>
      {open === "rename" ? (
        <RenameItemDialog
          title="Rename pin"
          fieldLabel="Name in the sidebar"
          initialName={pin.name}
          onConfirm={(name) => sourcesAPI.set(pin.id, { name })}
          onClose={close}
        />
      ) : null}
      {open === "sizes" ? <SizesDialog root={place} onClose={close} /> : null}
      {open === "keep" ? <KeepCopyDialog source={pin} sources={all} onClose={close} /> : null}
      {open === "left-out" ? (
        <LeftOutDialog source={pin} folders={leftOut} onClose={close} />
      ) : null}
      {open === "copies" ? <CopiesDialog source={pin} onClose={close} /> : null}
      {open === "duplicates" ? <EverywhereDuplicatesDialog sources={all} onClose={close} /> : null}
    </div>
  );
}

/** The folders pinned on this computer, in the person's own order. */
export function PinRows({
  places,
  current,
  onGo,
}: {
  places: SourcePlaces | null;
  current: FilesPlace | null;
  onGo: GoTo;
}) {
  const pins = usePins(places);
  const gone = useGonePins(pins, places?.volumes, current);
  const reorder = usePointerReorder({
    scope: "files-pins",
    axis: "y",
    getDrag: (id) => ({ id, label: pins.find((pin) => pin.id === id)?.name ?? "Pin" }),
    onDrop: (drag, target, after) => movePin(pins, drag.id, target, after),
    onKeyboardMove: (id, direction) => stepPin(pins, id, direction),
  });
  return (
    <NavList {...reorder}>
      {pins.map((pin) => (
        <PinRow
          key={pin.id}
          pin={pin}
          pins={pins}
          places={places}
          gone={gone[pin.id]}
          current={current}
          onGo={onGo}
        />
      ))}
    </NavList>
  );
}

/** Asks before a pin goes, whether it was unpinned from the sidebar or from a folder's own menu. */
export function UnpinDialog() {
  const pin = useUnpinning((state) => state.pin);
  if (!pin) return null;
  return (
    <ConfirmDeleteDialog
      open
      onOpenChange={(open) => {
        if (!open) askUnpin(null);
      }}
      title={`Unpin ${pin.name}?`}
      what="The folder and everything in it stay where they are. If Misty keeps a copy of it, that copy is no longer updated."
      confirmLabel="Unpin"
      onConfirm={() => sourcesAPI.remove(pin.id)}
    />
  );
}
